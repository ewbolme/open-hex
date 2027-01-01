# Open-Hex Goal Progress

- **Status:** **13 / 17 CUTS COMPLETE (12 on `origin/goal-mode` @ `dd4e150`, Cut 12 `match_protocol` `VERIFIED` & pushed on `origin/cut-12-match-protocol` awaiting Machine 2 peer review before owner-merge).**
- **Timestamp:** 2027-01-01T01:55:00-06:00 (`2027-01-01T07:55:00Z`)
- **Branch:** `cut-12-match-protocol` (branched from `goal-mode` @ `dd4e150`)
- **Goal Starting Revision:** `34e307ae8fa875fc06806dafe28199ff6e4997ca`
- **Cut 12 Starting Revision:** `fd9db28` (design frozen after 3 Goldfish iterations)
- **Last Completed Cut:** **Cut 12 `match_protocol`** (`VERIFIED` on `origin/cut-12-match-protocol`, `DEC-109`; `103/103` native + `4/4` `wasm32` + `clippy`/`doc`/`fmt`/`xtask check` + `scenarios/europe_atlantic` Step 4c probe PASS)
- **Current Cut:** Awaiting Machine 2 peer review of Cut 12 (`origin/cut-12-match-protocol`) and Machine 2's upcoming cuts (`origin/cut-13-standard-ai`, `origin/cut-14-wasm-bridge`, `origin/cut-15-map-renderer`, `origin/cut-16-web-client`)
- **Current Phase:** Cut 12 Step 6 Finalized (`VERIFIED`) — pushed for Machine 2 peer review & owner-merge gate
- **Active Workers:** None
- **Test Lock State:** UNLOCKED (`.test_lock.json` removed in Step 6 finalization)
- **Generated ABI Version:** `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` (151 files across 21 root DTOs in `packages/protocol-types/generated/` + `crates/tactical_executor/src/protocol_abi.rs`)
- **Decision Ledger:** `docs/openspec/elephant-decisions.md` (`DEC-001`–`DEC-109`; next ID **`DEC-110`**)

---

## Latest Quota Reading (`C:\Users\ericw\.gemini\bin\agy usage --json`)

- **Checked At:** `2027-01-01T01:06:45-06:00` (`2027-01-01T07:06:45Z`) — All pools well above 10% floor
  - `gemini-weekly`: **`65.47%` remaining**, resets `2027-01-07T22:00:39Z`
  - `gemini-5h`: **`77.31%` remaining**, resets `2027-01-01T10:45:28Z`
  - `3p-weekly`: `60.53%` remaining, resets `2027-01-06T00:21:23Z`
  - `3p-5h`: `100.00%` remaining, resets `2027-01-01T12:06:45Z`

---

## Reconciled Section 5 Dependency-Ordered Checklist (12 / 17 Completed)

| # | Cut Slug | Depends On | Reconciled Status | Key Paths / Verification Notes |
| :-: | :--- | :--- | :--- | :--- |
| 1 | `scenario_schema` | None | **Completed & Verified (`VERIFIED`)** | `crates/scenario_schema`, `crates/xtask`, `packages/protocol-types` (`9612b6d`) |
| 2 | `sim_core` | `scenario_schema` | **Completed & Verified (`VERIFIED`)** | `crates/sim_core`, `crates/xtask`, `packages/protocol-types` (`8e2b4f1`) |
| 3 | `fog_of_war` | `sim_core` | **Completed & Verified (`VERIFIED`)** | `crates/fog_of_war`, `crates/xtask`, `packages/protocol-types` (`a835662`) |
| 4 | `ground_and_supply` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/ground_and_supply` (`4d970a5`; `93/93` native + `4/4` `wasm32`) |
| 5 | `tactical_executor` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** | `crates/tactical_executor`, `crates/xtask`, `packages/protocol-types` (`0dc0896`) |
| 6 | `agent_prompts_and_memory` | `sim_core`, `fog_of_war`, `tactical_executor` | **Completed & Verified (`VERIFIED`)** | `packages/agent-prompts-and-memory` (`c87bc85`; `138/138` unit + `12/12` junction tests) |
| 7 | `llm_orchestrator` | `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory` | **Completed & Verified (`VERIFIED`)** *(first playable CLI land-only vertical slice)* | `packages/llm-orchestrator` (`e8896e6`; `185/185` unit + `46/46` Windows NTFS junction tests + live offline CLI probe PASS) |
| 8 | `economy_and_production` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/economy_and_production` (`0bf3425`; `87/87` native + `2/2` `wasm32`) |
| 9 | `campaign_and_events` | `sim_core`, `fog_of_war` | **Completed & Verified (`VERIFIED`)** | `crates/campaign_and_events` (`1010cbf` -> `c506cfa`; `100/100` native + `2/2` `wasm32`, Machine 2 peer review addressed `DEC-087`) |
| 10 | `naval_and_air_ops` | `sim_core`, `fog_of_war`, `ground_and_supply` | **Completed & Verified (`VERIFIED`)** *(Machine 2 owner-merged @ `9992cb9`)* | `crates/naval_and_air_ops` (`8f62e6e` -> peer note `15de632`/`f96c72f` -> Machine 2 revision `2f4869b`/`28e2aef` -> merged `9992cb9`; `173/173` native + `2/2` `wasm32`) |
| 11 | `turn_engine` | `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops` | **Completed & Owner-Merged (`VERIFIED` on `origin/goal-mode`)** | `crates/turn_engine` (`b620675` after M2 review `bdb0a66`, `DEC-098`; `75/75` native + `2/2` `wasm32`) |
| 12 | `match_protocol` | `turn_engine` | **Completed & Verified (`VERIFIED` on `origin/cut-12-match-protocol`)** | `crates/match_protocol` (`4b5373b` + `DEC-109`; `103/103` native + `4/4` `wasm32`, Code Critic Iter 2 `APPROVED` `0` Blockers; awaiting M2 review -> M1 owner-merge) |
| 13 | `standard_ai` | `turn_engine`, `tactical_executor` | **Assigned to Machine 2** (`origin/cut-13-standard-ai`) | Review & push `m1-review-of-standard_ai.md` to branch; Machine 2 merges |
| 14 | `wasm_bridge` | `scenario_schema`, `turn_engine`, `match_protocol`, `tactical_executor`, `standard_ai` | **Assigned to Machine 2** (`origin/cut-14-wasm-bridge`) | Review & push `m1-review-of-wasm_bridge.md` to branch; Machine 2 merges |
| 15 | `map_renderer` | `wasm_bridge` | **Assigned to Machine 2** (`origin/cut-15-map-renderer`) | Review & push `m1-review-of-map_renderer.md` to branch; Machine 2 merges |
| 16 | `web_client` | `wasm_bridge`, `llm_orchestrator`, `map_renderer` | **Assigned to Machine 2** (`origin/cut-16-web-client`) | Review & push `m1-review-of-web_client.md` to branch; Machine 2 merges |
| 17 | `europe_atlantic_scenario` | `scenario_schema` | **Completed & Owner-Merged (`67a5bc4` on `origin/goal-mode`)** | Machine 2 responded (`649f07c`) to `m1-review-of-europe_atlantic_scenario.md` (`667f2a8`) and merged into `origin/goal-mode` |

---

## Tracked Cross-Cut Notes & Standing Environment Rules

1. **Symmetric Owner-Merge & Peer-Review Protocol:** Each machine develops its cut on `cut-<N>-<slug>`, pushes `VERIFIED` for the peer machine to review and commit `docs/openspec/peer-notes/<m1|m2>-review-of-<cut>.md` directly onto that branch, responds under `## Owner Response` with at most one bounded revision pass, and **the cut's owner merges its own cut into `origin/goal-mode`**. Dependent cuts start only after prerequisites land on `origin/goal-mode`.
2. **Workspace `serde_json` Pin (`DEC-016`, `DEC-033`, `DEC-037`):** Root `Cargo.toml` pins `serde_json = "1.0.154"`.
3. **SDD-EGM Plugin on `feat/build-v1.5-practical-verification` (`c4f4f6b`, plugin.json `1.4.1`):** Elephant implements production code directly and runs Step 4c Practical Verification; `sdd_egm_red_implementer` owns all locked tests.
4. **Windows Tooling & Strict Guardrails:**
   - VS BuildTools path: `C:\Program Files (x86)\Microsoft Visual Studio\18\BuildTools\VC\Auxiliary\Build\vcvars64.bat`.
   - Always set `CARGO_BUILD_JOBS=8` and `-j 8` on every `cargo` command.
   - Run `git add/commit/push/fetch/merge/checkout`, `agy usage --json`, `pnpm install/add/remove/update`, and Windows NTFS junction tests as separate single clean literal `BypassSandbox: true` commands.
   - Strict Design Altitude (Cuts 11 & 12): zero code or internals in `design.md`.

---

## Exact Next Action

1. Start `/sdd-egm-build match_protocol` (v1.5 iterative outcome-driven build: working build plan -> crate stubs -> Red `sdd_egm_red_implementer` -> Test Audit -> Confirmation 1 -> `.test_lock.json` -> Elephant Green -> native + `wasm32` + workspace + `xtask check` -> Code Critic -> Finalization `VERIFIED`).
2. Push `origin/cut-12-match-protocol` for Machine 2 peer review, respond under `## Owner Response`, and owner-merge into `origin/goal-mode`.
3. Watch `origin` for Machine 2's cut branches (`origin/cut-13-standard-ai` etc.), reviewing each on its branch without merging it.
2. Watch `origin` for Machine 2's `cut-13-standard-ai` and subsequent UI branches (`cut-14-wasm-bridge`, `cut-15-map-renderer`, `cut-16-web-client`), reviewing each on its own branch without merging it.
