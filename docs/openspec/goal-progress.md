# Open-Hex Goal Progress

- **Status:** ACTIVE — Cut 6 (`agent_prompts_and_memory`) Step 5 Code Critic Iteration 3 **`APPROVED`** (`0` Blocker, `5` Major, `4` Nit; `13/16` Iter 2 `RESOLVED`; `25/25` production files clean full-audited); Applying 5 Accepted Surgical Code Fixes (`CODE-001`, `CODE-002`, `CODE-003`, `CODE-006`, `CODE-007` per `DEC-053`)
- **Timestamp:** 2026-12-29T05:44:00-06:00 (`2026-12-29T11:44:00Z`)
- **Branch:** `goal-mode` (Cut 6 starting revision `0dc0896`; Round 3 polish starting revision `98bced7` + Iter 3 report commit)
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Cut 6 (`agent_prompts_and_memory`) Starting Revision:** `0dc0896`
- **Last Completed Cut:** Cut 5 `tactical_executor` (`VERIFIED` @ `0dc0896`; `95/95` native+stdio, `3/3` `wasm32`, `28/28` `xtask`, Code Critic Iter 2 `APPROVED` + `CODE-019` `PASS`)
- **Current Cut:** Cut 6 `agent_prompts_and_memory` (depends on `sim_core`, `fog_of_war`, `tactical_executor` — all `VERIFIED`)
- **Current Phase:** `/sdd-egm-build agent_prompts_and_memory` Step 5.3 (Iter 3 Surgical Polish: 5 accepted production fixes across 4 files -> Delta Code Critic Iter 4 -> Step 6 Finalization)
- **Test Lock State:** SEALED (`LOCK_DIGEST = 4852ec9d6c2cd530c05e809e11281b80ae9c613252fdee8a9e3b00539f3c3b07`, `LOCK_COMMIT = 7fbae26310d0d05e81b4c97ad3e342c30e3ac412`, 7 files under `packages/agent-prompts-and-memory/tests`)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-053`; next ID **`DEC-054`**)

---

## Latest Quota Guard Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2026-12-29T05:43:18-06:00` (`2026-12-29T11:43:18Z`) — **ALL POOLS > 10% (CLEAR TO PROCEED)**
  - `gemini-weekly`: **`69.6%` remaining** (`0.69557`), resets `2026-12-31T22:00:39Z`
  - `gemini-5h`: **`67.8%` remaining** (`0.67758`), resets `2026-12-29T15:38:26Z`
  - `3p-weekly`: `100.0%` remaining
  - `3p-5h`: `100.0%` remaining

---

## Reconciled Section 5 Dependency-Ordered Checklist (5 / 17 Completed)

| # | Cut Slug | Depends On | Reconciled Status | Key Paths / Verification Notes |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `scenario_schema` | None | **Completed & Verified (`VERIFIED`)** | `crates/scenario_schema`, `crates/xtask`, `packages/protocol-types` (`9612b6d`; `52+` native + `14` CLI + `5/5` Windows NTFS junction tests PASS) |
| 2 | `sim_core` | `scenario_schema` | **Completed & Verified (`VERIFIED`)** | `crates/sim_core`, `crates/xtask`, `packages/protocol-types` (`8e2b4f1`; native + `wasm32` parity PASS) |
| 3 | `fog_of_war` | `sim_core` | **Completed & Verified (`VERIFIED`)** | `crates/fog_of_war`, `crates/xtask`, `packages/protocol-types` (`a835662`; native + `wasm32` parity + `testkit` `ReferenceEngine` PASS) |
| 4 | `ground_and_supply` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/ground_and_supply` (`4d970a5`; `93/93` native + `4/4` `wasm32`, Code Critic Iter 2 `APPROVED` `0/0/0`) |
| 5 | `tactical_executor` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** | `crates/tactical_executor`, `crates/xtask`, `packages/protocol-types` (`95/95` native+stdio, `3/3` `wasm32`, `28/28` `xtask` [+ `5/5` NTFS junction], Code Critic Iter 2 `APPROVED` `0/0/1` + `CODE-019` narrow re-check `PASS`) |
| 6 | `agent_prompts_and_memory` | `sim_core`, `fog_of_war`, `tactical_executor` | **In Progress — `/sdd-egm-build` (Step 5 Iter 3 `APPROVED`, Final Polish)** | `docs/openspec/specs/agent_prompts_and_memory/design.md`, `code_critic_report.md` Iter 3 `APPROVED` (`0/5/4`), `133/133` tests PASS, `packages/agent-prompts-and-memory` |
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | Pending *(first playable CLI land-only vertical slice)* | TypeScript package + `127.0.0.1` launcher/proxy + headless CLI spawning `open-hex-stdio-host`; `docs/openspec/specs/llm_orchestrator/` |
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

## Cut 5 (`tactical_executor`) Summary & Key Interfaces Frozen for Downstream Cuts

- **Design Spec:** `docs/openspec/specs/tactical_executor/design.md` (`sdd_impl_status: VERIFIED`, all 8 §4.1 deliverables `[x]`; 3 full 7-lens Goldfish reviews `REV-001`–`REV-089` + cut-local mid-build amendment `DEC-039`)
- **Immutable Reports Retained:**
  - `docs/openspec/specs/tactical_executor/test_audit_report.md` (Iter 3 & Step 4.5 Iter 4 `APPROVED`, `0` Blockers, `test_fidelity: PASS`)
  - `docs/openspec/specs/tactical_executor/code_critic_report.md` (Iter 2 `APPROVED`, `0` Blocker, `0` Major, `1` Nit `CODE-019` closed and verified `PASS` via narrow `sdd_egm_code_auditor_general` re-check)
- **What Cut 5 Delivered:**
  1. **21-Root-DTO Wire ABI & Dual Rust/TS Fingerprint (`G-1`):** `packages/protocol-types/generated/` (`151` files: 21 root JSON Schemas + 128 TS DTOs + `ts/protocol_abi.ts` + `ts/index.ts`, verified by `pnpm --filter @open-hex/protocol-types build` and Node ESM import) synced 1:1 with LF-pinned `crates/tactical_executor/src/protocol_abi.rs` (`PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`).
  2. **Stage 2 / Stage 3 Boundaries (`DEC-036`):** Stage 2 strategic actions reuse `sim_core::TurnAction` directly; Cut 5 exports `Stage2aDeltaSummary` and `compute_stage2a_delta_summary(before: &FowView, after: &Stage2ValidationView)` (`G-5`, zero FoW/private enemy leakage). Cut 6 (`agent_prompts_and_memory`) owns LLM-only Stage 2 response wrappers.
  3. **Uniform Rust-Side Subtree Ownership Validation & Domain-Isolated `FallbackPolicy` (`G-2`, `INV-4`):** `validate_theater_plan_bundle` validates `RoleTopology` (bijection + per-power sparse roles), cycle-guarded command subtrees, `DiplomaticStatusView` ownership, O(1) nested caps, and spatial predicates across ground/air/naval plans, degrading invalid targets deterministically (`Hold` / `RepeatPriorPlan`).
  4. **Deterministic Bounded Pathfinding & Live FoW Execution (`G-3`, `G-4`):** Clockwise 6-neighbor land/sea A* (`MAX_FORWARD_ASTAR_NODES = 2_048`) + goal-centered backward Dijkstra (`MAX_STRATEGIC_SEARCH_NODES = 512`, `state_revision`-invalidated) + `DeterministicTacticalExecutor` (Phase A air, Phase B naval, Phase C combined-arms ground + live post-move adaptation + `AiRngKey` tie-breaking, Phase D `FieldHq` repositioning, partial-commit `TacticalHaltError`, `victor().is_some()` short-circuit).
  5. **Generic `EngineTransportHost` & Native `open-hex-stdio-host` Binary (`G-6`):** Generic `EngineTransportHost<E, F, X>` (`pub fn engine(&self) -> Option<&E>` ready for Cut 14 `wasm_bridge` composition; `GetRenderSlice` omitted from Cut 5 envelope per `DEC-036`), strict RFC 4648 base64 `.openhex` loading (`23 MiB` cap) + native `DirectoryPath`, `open-hex-stdio-host` gated behind `required-features = ["stdio-host"]`, zero `codegen`/`testkit`/`stdio-host` leakage into `wasm32`.
  6. **Upstream Integrity (`INV-6`):** Zero edits to Cut 1–4 crates (`scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`).

---

## Tracked Cross-Cut Notes & Deferred Maintenance Items

1. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`, `CODE-003`):** Root `Cargo.toml:13` pins `serde_json = "1.0.154"` (offline `Cargo.lock` preserved across Cuts 1–5; no workspace crate enables `raw_value`, parses untrusted `Value`/`RawValue`, or deserializes `bool`-keyed maps). Upgrade to `serde_json >= 1.0.157` in a dedicated cross-cut dependency maintenance commit when ready.
2. **Cut 14 Prerequisite (`wasm-pack`):** Verify/install `wasm-pack` on `PATH` before `/sdd-egm-build wasm_bridge`.
3. **Windows Environment & Standing Tooling Notes:**
   - Native sandboxed `cargo` commands must wrap VS BuildTools `vcvars64.bat`: `cmd /c 'call "C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >NUL && set CI=true && ...'`.
   - `git add`, `git commit`, `git push`, `C:\Users\ericw\.gemini\bin\agy usage --json`, `pnpm install`/`add`/`remove`/`update`, and Windows NTFS junction tests (`cargo test -p xtask windows_`, `cargo test -p scenario_schema --features cli junction`) must run as separate single clean literal commands with `BypassSandbox: true`.
   - Root `AGENTS.md` enforces repository readable code and tests rules (always pass `RepoRulesFiles: ["AGENTS.md"]` + verbatim `DefaultRules` to SDD-EGM workers/auditors).
   - User granted permission to push verified commits to `origin/goal-mode` (keep pure-test Red baseline commits local until Green passes so `--amend` never rewrites pushed history).

---

## Exact Next Action

1. Commit Iter 3 `code_critic_report.md` + `DEC-053` + `goal-progress.md` and push to `origin/goal-mode`.
2. Execute Step 5.3 strictly-additive Red (`CODE-001`, `CODE-002`, `CODE-003`, `CODE-006`, `CODE-007`) -> True Red proof & zero deleted lines -> local commit -> re-snapshot `.test_lock.json` -> single-pass Fresh Green over 4 files -> verify `.test_lock.json` & full Step 4a + Windows NTFS junction check -> commit & push -> single-shard Delta Code Critic Iteration 4 over those 4 files.
3. On Iteration 4 `APPROVED`, execute Confirmation 3 + Step 6 Finalization for Cut 6 (`sdd_impl_status: VERIFIED`, all 7 §4.1 deliverables `[x]`, `architecture_brief.md` Cut 6 `Completed`, unlock `.test_lock.json`, concordance lint + workspace health, commit & push).
4. Proceed directly into **Cut 7 (`llm_orchestrator`)** (`/sdd-egm-draft-and-discuss` -> `/sdd-egm-review` -> `/sdd-egm-build`) to deliver the **first playable CLI land-only vertical slice**, then continue sequentially through Cuts 8–17 and final end-to-end playable MVP verification.
