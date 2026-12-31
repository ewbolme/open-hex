# Open-Hex Goal Progress

- **Status:** IN PROGRESS — Cut 9 (`campaign_and_events`) `/sdd-egm-build` Step 4 Implementation + Step 4c Practical Verification COMPLETE (`81/81` native + `2/2` `wasm32` PASS, `0` warnings, `TEST_LOCK_VERIFIED`); checkpointing Step 4 & entering Step 5 Code Critic Swarm (user authorized running down remaining pre-reset weekly quota ahead of `2026-12-31T22:00:39Z` refresh; normal 10% Quota Guard resumes immediately after reset).
- **Timestamp:** 2026-12-31T15:18:00-06:00 (`2026-12-31T21:18:00Z`)
- **Branch:** `goal-mode`
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Last Completed Cut:** Cut 8 `economy_and_production` (`VERIFIED` @ `0bf3425`; `87/87` native + `2/2` `wasm32` tests, `0` clippy warnings native/`wasm32`, `xtask check` PASS, Code Critic Iter 2 `APPROVED` `0/0/1`, `15/15` files clean full-audited)
- **Current Cut:** Cut 9 `campaign_and_events` (starting revision `0bf3425`; `CutBase`: `1320b96c772a565d30626f474c2df56880a66d93`; depends on `sim_core`, `fog_of_war` — both `VERIFIED`)
- **Current Phase:** `/sdd-egm-build campaign_and_events` — Step 4a + Step 4c COMPLETE & Confirmation 2 APPROVED (`DEC-084`), ready to checkpoint Step 4 production code and dispatch Step 5 `sdd_egm_synthesizer_code_critic` Iteration 1 (`red_worker_id`: `9c004bde-95ec-44c6-809a-7b4eb655e1d7`; `<lock_args>`: `--test-dir crates/campaign_and_events --test-glob "tests/**" --test-glob "src/unit_tests/**"`)
- **Active Workers:** None (zero running subagents)
- **Test Lock State:** SEALED & VERIFIED (`17` files intact; `LOCK_DIGEST = e1a9ffbd6cd723c9cb341af2acf1b12b22a77baa470cf1c35778b58f703e82d5`; `LOCK_COMMIT = f1a2cfaf2951e2e719d5c60d552387d72926adc9`)
- **Local Commits Ahead of `origin/goal-mode` (`683113d`):** `6b9a7ce` (Step 2 wiring/stubs), `ce66c76` (Step 2 original Red — preserved), `7191ba5` (Test Audit Iter 1 report), `a60fcdc` (Step 3.5 round 1 repair `TEST-001..TEST-032`), `f1a2cfa` (Test Audit Iter 2 `APPROVED` report) + upcoming Step 4 Green commit (pushing to `origin/goal-mode` once Step 4 commit is verified)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-084`; next ID **`DEC-085`**)

---

## Latest Quota Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-31T15:07:30-06:00` (`2026-12-31T21:07:30Z`) — **ACTIVE (Temporary Pre-Reset Override Authorized by User)**
  - `gemini-weekly`: **`7.10%` remaining** (`0.07104`), resets **`2026-12-31T22:00:39Z`** (`2026-12-31T16:00:39-06:00` — ~42 min remaining)
  - `gemini-5h`: **`79.15%` remaining** (`0.79151`), resets `2027-01-01T00:45:28Z`
  - `3p-weekly`: `60.53%` remaining, resets `2027-01-06T00:21:23Z`
  - `3p-5h`: `64.81%` remaining, resets `2027-01-01T00:45:19Z`
- **Quota Policy:** Continue through this pre-reset window per explicit user authorization; restore strict 10% Quota Guard immediately after `2026-12-31T22:00:39Z` weekly refresh.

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
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | **In Progress — Step 4a + 4c PASS, Entering Step 5 Code Critic** | `crates/campaign_and_events` (`DEC-079`–`DEC-084`; `81/81` native + `2/2` `wasm32` hash parity, `0` clippy/rustdoc warnings, `xtask check` PASS, Step 4c `256x128` + `FowSession` replay + 2,000-day calendar probes PASS) |
| 10 | `naval_and_air_ops` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Assigned to Machine 2** (`origin/cut-10-naval-and-air-ops`) | Merge & peer-review (`m1-review-of-naval_and_air_ops.md`) once `VERIFIED` |
| 11 | `turn_engine` | `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops` | Pending **(Machine 1)** | `docs/openspec/specs/turn_engine/` *(unblocks Machine 2 Barrier A)* |
| 12 | `match_protocol` | `turn_engine` | Pending **(Machine 1)** | `docs/openspec/specs/match_protocol/` *(unblocks Machine 2 Barrier B)* |
| 13 | `standard_ai` | `turn_engine`, `tactical_executor` | **Assigned to Machine 2** (`origin/cut-13-standard-ai`) | Merge & peer-review (`m1-review-of-standard_ai.md`) once `VERIFIED` |
| 14 | `wasm_bridge` | `scenario_schema`, `turn_engine`, `match_protocol`, `tactical_executor`, `standard_ai` | **Assigned to Machine 2** (`origin/cut-14-wasm-bridge`) | `crates/wasm_bridge`, `packages/wasm-bridge` |
| 15 | `map_renderer` | `wasm_bridge` | **Assigned to Machine 2** (`origin/cut-15-map-renderer`) | `docs/openspec/specs/map_renderer/` *(computer-use browser check)* |
| 16 | `web_client` | `wasm_bridge`, `llm_orchestrator`, `map_renderer` | **Assigned to Machine 2** (`origin/cut-16-web-client`) | `docs/openspec/specs/web_client/` *(computer-use browser playtest)* |
| 17 | `europe_atlantic_scenario` | `scenario_schema` | **Assigned to Machine 2** (`origin/cut-17-europe-atlantic-scenario`) | Merge & peer-review (`m1-review-of-europe_atlantic_scenario.md`) once `VERIFIED` |

---

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"`. Upgrade to `>= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Verify/install `wasm-pack` on `PATH` before `/sdd-egm-build wasm_bridge`.
3. **SDD-EGM Plugin on `feat/build-v1.5-practical-verification` (`c4f4f6b`, plugin.json `1.4.1`):** Elephant authors & repairs production code directly and runs Step 4c Practical Verification; `sdd_egm_red_implementer` owns all locked tests; `sdd_egm_code_auditor_practical_verification` joins Code Critic.
4. **Cut 7 Human Playtest Checklist Pending:** Manual opt-in live cloud/local LLM playtests in `docs/openspec/specs/llm_orchestrator/design.md` §4.3.3 #2 remain pending human acceptance (no unapproved paid calls).
5. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Remote Push Policy:** Push verified commits to `origin/goal-mode`; keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history.
6. **Machine 1 / Machine 2 Parallel Coordination & Strict Design-Altitude Rules (`docs/openspec/machine2-prompt.md`):**
   - **Cut Ownership:** Machine 1 owns **Cut 9 -> Cut 11 (`turn_engine`) -> Cut 12 (`match_protocol`)** on `goal-mode`. Machine 2 owns **Cut 10 -> Cut 17 -> Cut 13 -> Cut 14 -> Cut 15 -> Cut 16** on dedicated branches (`origin/cut-*`).
   - **Autonomous GitHub Sync & Bounded Peer Review:** Fetch/verify/merge Machine 2's `VERIFIED` branches into `goal-mode`, write `docs/openspec/peer-notes/m1-review-of-<cut>.md`, fold `decisions-machine2-<cut>.md`, and respond to `origin/peer-notes-m2` (`## Owner Response` + at most 1 bounded revision pass).
   - **Strict Design Altitude (Cuts 11 & 12):** Keep `design.md` strictly to public interfaces, observable behavior, game rules, invariants, error codes, and verification plans — zero `pub(crate)` signatures, zero Rust cast/field expressions, zero internal indexing/search algorithms.

---

## Exact Next Action

1. Checkpoint Step 4 verified production implementation (`crates/campaign_and_events/src/*.rs` excluding `src/unit_tests/**`, plus `docs/openspec/elephant-decisions.md` and `docs/openspec/goal-progress.md`) locally via `git --literal-pathspecs` and push verified green Cut 9 branch to `origin/goal-mode`.
2. Run Cut 9 Step 5 Post-Green Code Critic Swarm: initialize `<scratch>/cut9_clean_audited_code.json` to `[]`, run `sdd_egm_diff_index.py --iteration 1 --out-plan` across all 17 Cut 9 production/config files (`Cargo.toml`, `crates/campaign_and_events/Cargo.toml`, and 15 `crates/campaign_and_events/src/*.rs`), dispatch `sdd_egm_synthesizer_code_critic` (`Gemini Helium (XHigh)`, `ReviewSlots: unknown`, `RepoRulesFiles: ["AGENTS.md"]`, verbatim `DefaultRules`, zero Elephant narrative), triage, repair if needed, confirm Confirmation 3, and finalize Cut 9 (`VERIFIED`) in Step 6.
3. Autonomously check `git fetch origin` for Machine 2's `origin/cut-10-naval-and-air-ops` and `origin/peer-notes-m2`, restore strict 10% Quota Guard after `2026-12-31T22:00:39Z` weekly refresh, then advance to Cut 11 (`turn_engine`) -> Cut 12 (`match_protocol`).
