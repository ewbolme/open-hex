# Open-Hex Goal Progress

- **Status:** PAUSED (USER-REQUESTED) — Cut 9 (`campaign_and_events`) `/sdd-egm-draft-and-discuss` and 3-iteration 7-lens Goldfish Design Review (`/sdd-egm-review`, `REV-001`–`REV-106`, `DEC-079`–`DEC-082`, `review_triage_log.md` 106 decisions, `0` unresolved blockers, concordance lint `0`, workspace health `PASS`) completed. Paused cleanly before `/sdd-egm-build campaign_and_events` per explicit user request (*"lets stop after we finish our design review of cut 9 as quota is getting a bit low"*); no auto-resume timer scheduled.
- **Timestamp:** 2026-12-29T18:05:00-06:00 (`2026-12-30T00:05:00Z`)
- **Branch:** `goal-mode`
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Last Completed Cut:** Cut 8 `economy_and_production` (`VERIFIED` @ `0bf3425`; `87/87` native + `2/2` `wasm32` tests, `0` clippy warnings native/`wasm32`, `xtask check` PASS, Code Critic Iter 2 `APPROVED` `0/0/1`, `15/15` files clean full-audited)
- **Current Cut:** Cut 9 `campaign_and_events` (starting revision `0bf3425`; depends on `sim_core`, `fog_of_war` — both `VERIFIED`)
- **Current Phase:** Ready for `/sdd-egm-build campaign_and_events` (Design Review Iterations 1–3 converged and remediated; awaiting user instruction to resume)
- **Active Workers:** None
- **Test Lock State:** UNLOCKED (no active test lock)
- **Last Local Commit:** Pending Cut 9 Iter 3 design-review completion commit (prior `87ae71f` synced to `origin/goal-mode`)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-082`; next ID **`DEC-083`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T18:04:54-06:00` (`2026-12-30T00:04:54Z`) — **OK (ALL POOLS > 10%; USER-PAUSED TO CONSERVE WEEKLY QUOTA)**
  - `gemini-5h`: **`23.44%` remaining** (`0.23437`), resets `2026-12-30T01:38:26Z`
  - `gemini-weekly`: **`13.16%` remaining** (`0.13158`), resets `2026-12-31T22:00:39Z`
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
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | **Design Reviewed — Ready for `/sdd-egm-build`** *(paused per user request)* | `docs/openspec/specs/campaign_and_events/design.md` (`DEC-079`–`DEC-082`; 3-iter Goldfish review `REV-001`–`REV-106`, `106` decisions in `review_triage_log.md`, `0` unresolved blockers, lint `0`, health `PASS`; 4 build deferrals: `REV-026`, `REV-027`, `REV-028`, `REV-062`) |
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
3. **SDD-EGM Plugin Upgraded to v1.4.0 (`2026-12-29`, user-requested):** Installed plugin at `~/.gemini/config/plugins/sdd-egm` replaced v1.3.1 -> v1.4.0 (`google/sdd-egm` `01e8a8f`; v1.3.1 backup kept in the conversation scratch dir). `/sdd-egm-draft-and-discuss` is renamed **`/sdd-egm-design`** — use `/sdd-egm-design <cut>` -> `/sdd-egm-review <cut>` -> `/sdd-egm-build <cut>` for Cuts 10–17. v1.4.0 also adds a reviewer-capacity preflight (`skills/sdd-egm-guide/references/review-capacity.md`, `ReviewSlots`), batched `batch_id` remediation ACKs in `/sdd-egm-review`, and `skills/sdd-egm-build/references/checkpoints.md`; re-read each SKILL.md before use on resume.
4. **Cut 7 Human Playtest Checklist Pending:** Manual opt-in live cloud/local LLM playtests in `docs/openspec/specs/llm_orchestrator/design.md` §4.3.3 #2 remain pending human acceptance (no unapproved paid calls).
5. **User Session Directives & Windows Tooling:**
   - **Rust Build Parallelism Cap (`-j 8`):** Always set `CARGO_BUILD_JOBS=8` and pass `-j 8` on every `cargo` command (wrapped with VS BuildTools `vcvars64.bat` in sandboxed native calls).
   - **Clean Single Commands for `BypassSandbox: true`:** `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction/symlink tests must each run as separate single clean literal commands.
   - **Repository Rules:** Always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers and auditors.
   - **Remote Push Policy:** Push verified commits to `origin/goal-mode`; keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history.

---

## Exact Next Action (On Resume)

1. Re-run Quota Guard (`C:\Users\ericw\.gemini\bin\agy usage --json`) and confirm all pools `> 10%` (`gemini-weekly` resets `2026-12-31T22:00:39Z`).
2. Read `sdd-egm-build/SKILL.md`, `references/procedural.md`, and `references/default-repo-rules.md`, then start `/sdd-egm-build campaign_and_events` (starting revision = HEAD of Cut 9 design-review completion commit):
   - Pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to Red, Test Audit, Green, and Code Critic.
   - Enforce `CARGO_BUILD_JOBS=8` / `-j 8` with VS BuildTools `vcvars64.bat` on all native `cargo` commands.
   - Carry all 4 Cut 9 `[DEFERRED_TO_IMPLEMENTATION]` items into Green: `REV-026` (internal headroom helper signature), `REV-027` (`.get(&prompt.default_option_id)` under `clippy::indexing_slicing`), `REV-028` (`use sim_core::DiplomaticStatusView;`), and `REV-062` (batch `&BTreeSet<ShipId>` call to `world.sink_ships_in_task_force`).
   - Follow `REV-081` (`DEC-082`): test malformed-static `EventEffect` and zero-node `SpawnUnit` fallback via crate-internal `pub(crate)` pure unit tests in Green while public-API integration tests verify reachable `StaticScenario`/`WorldState` paths (e.g., runtime-removed `FieldHq` fallback, `next_entity_seq` cumulative headroom, Phase 2b 3-sweep simultaneous collapse, `CINV-2` `RespondDecision` message indistinguishability, `wasm32` hash parity).
3. After Cut 9 reaches `VERIFIED`, continue sequentially through Cuts 10–17 (`naval_and_air_ops` -> `turn_engine` -> `match_protocol` -> `standard_ai` -> `wasm_bridge` -> `map_renderer` -> `web_client` -> `europe_atlantic_scenario`) and run final cross-cut + live end-to-end MVP verification.
