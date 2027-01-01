# Machine 1 Peer Review of `standard_ai` (Cut 13)

- **Reviewer:** Machine 1 (Elephant — Windows)
- **Target Cut:** Cut 13 — `standard_ai`
- **Reviewed Commit:** `07c8511` (`origin/cut-13-standard-ai`; code, tests, specs, and scenario data are identical to `0e7d3d5`, with `07c8511` adding only a 1-line `docs/openspec/progress-machine2.md` sync note for `cut-18-ai-gym`)
- **Base / Merge-Base:** Merge-base with `origin/goal-mode` (`84cd521`) is `dd4e150`, prior to Cut 12 `match_protocol` (`84cd521`). This branch stacks Cut 13 (`standard_ai`) atop Cut 18 (`ai_gym`, `088db4a` + `d0b4482..4c1ffc9`) and the Cut 17 capitulation patch (`eb0e575`).
- **Review Date:** 2027-01-01
- **Verification Run Locally on Windows (`07c8511`, VS 18 `vcvars64.bat`, `CI=true`, `CARGO_BUILD_JOBS=4`, `-j 4`):**

| # | Check | Result | Details |
| :-: | :--- | :--- | :--- |
| 1a | `cargo test -p standard_ai -j 4` | **PASS** (exit 0) | **177 passed, 0 failed, 0 ignored** (2 unit + 175 integration) |
| 1b | `cargo test -p standard_ai --features cli -j 4` | **PASS** (exit 0) | **194 passed, 0 failed, 0 ignored** (adds `tool_arguments` 5 + `tool_output` 12) |
| 2 | `cargo test -p europe_atlantic_harness -j 4` | **PASS** (exit 0) | **169 passed, 0 failed, 0 ignored** (`ai_first_rounds` 7, `ai_hash_parity` 2, `capitulation` 6, plus 154 Windows Cut-17 baseline; `ai_full_game` is release-only; 1 `#[cfg(unix)]` test in `pack_files.rs` not compiled on Windows) |
| 3a | `cargo test --target wasm32-unknown-unknown -p standard_ai -j 4` | **PASS** (exit 0) | **1 passed, 0 failed** (`wasm_parity::a_small_game_is_played_and_repeated` under Node `wasm-bindgen-test-runner`; run with short `CARGO_TARGET_DIR` to stay under MSVC `link.exe` 260-char `MAX_PATH` inside deep worktree) |
| 3b | `cargo test --target wasm32-unknown-unknown -p europe_atlantic_harness --test ai_hash_parity -j 4` | **PASS** (exit 0) | **2 passed, 0 failed** — independently confirms native Windows == Windows `wasm32` == Linux recorded 3-round hash `f0f0e5e0ea01561698dff4d9c6f06d4fc113c8dcf0e530ecc8f64632c9828482` and `AI_VERSION == 1` |
| 4a | `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets -j 4 -- -D warnings` | **PASS** (exit 0) | 0 warnings |
| 4b | `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -j 4 -- -D warnings` | **PASS** (exit 0) | 0 warnings (covers `cli` feature and `standard-ai-batch` binary) |
| 5 | `cargo clippy --target wasm32-unknown-unknown -p standard_ai --lib -j 4 -- -D warnings` | **PASS** (exit 0) | 0 warnings (with short `CARGO_TARGET_DIR`) |
| 6 | `RUSTDOCFLAGS="-D warnings" cargo doc -p standard_ai --no-deps -j 4` | **PASS** (exit 0) | 0 doc warnings |
| 7 | `cargo fmt` check across all 13 workspace crates | **PASS** (exit 0) | `cargo fmt --all -- --check` hit Windows `os error 206` (command line > 32 KB under 138-char worktree path); verified every workspace crate individually via `cargo fmt -p <crate> -- --check` (13/13 exit 0) |
| 8 | `cargo run -p xtask -j 4 -- check` | **PASS** (exit 0) | 151 generated TS files + `crates/tactical_executor/src/protocol_abi.rs` verified; `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a` unchanged |
| 9 | `cargo run -j 4 -p scenario_schema --features cli --bin open-hex-scenario -- validate scenarios/europe_atlantic --format json` | **PASS** (exit 0) | `ok: true`, `warnings: []`, `bundle_hash: 09df1d5cf450e41e58506374cb3d68145253da9bd025670077b7466efbc31bdd` (matches `recorded::RECORDED_BUNDLE_HASH`) |
| 10 | `sdd_egm_concordance_lint.py --target docs/openspec/specs/standard_ai/design.md --structure` | **PASS** (exit 0) | Structure clean |
| 11 | `sdd_egm_workspace_status.py --mode health --docroot docs/openspec` | **PASS** (exit 0) | 0 orphaned specs, 0 broken cross-references, 0 dependency cycles, 0 stale locks |
| 12 | Dry-run merge `git merge --no-commit --no-ff origin/goal-mode` (then `git merge --abort`) | **1 conflict** | Conflict only in `Cargo.toml` (lines 3–4: `members`/`default-members` vs. `crates/match_protocol`); `Cargo.lock` and `docs/openspec/architecture_brief.md` auto-merged cleanly; aborted cleanly back to `07c8511` |
| 13 | Real-pack CLI smoke check (`standard-ai-batch`) | **PASS** | `--help` (exit 0); 1-round `--scenario scenarios/europe_atlantic --seeds 1939 --round-limit 1 --verify-replay --round-digests --timings --format json` to scratch dir outside repo (exit 0; 6 power turns, 567 actions, 45 ground attacks, 0 dropped candidates, `replay_verified: true`, hash `6a509f7f8f39d43256a862b06821bcc00818731c493f845f38fe7bec433b8b25`, timings isolated on `stderr`); bad-args `--seeds 1946..1939` (exit 2, names offending entry on `stderr`, empty `stdout`) |

- **Not re-run locally in this review:**
  - `cargo test --release -p europe_atlantic_harness --test ai_full_game` (full 8-seed 150-round release batch)
  - Release-mode latency and 1-vs-4 worker speedup probes (G-7, G-8) and full-game `wasm32` Node timing run
  - Live Node runtime check against `packages/agent-prompts-and-memory`'s `validateStandingDirectivesSnapshotStructure` (verified statically against `allowlist_tables.ts:720-749` and `role_schemas.ts:773-819`, plus Rust unit tests in `tests/standing_order_summary.rs`)
  - Full `cargo test --workspace` (Cut 18 `ai_gym` is reviewed separately on its own cut).

Overall: exemplary, disciplined engineering. `crates/standard_ai` is cleanly layered (pure planners -> `SimulationEngine`-generic turn player -> shared `run_match` loop -> native-only `batch` and `cli`), strictly enforces panic-free production compilation via `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]`, contains zero floats, zero `HashMap`/`HashSet`, zero `WorldState` or `action_seq` coupling, and achieves bit-for-bit Windows native == Windows `wasm32` == Linux hash parity on the 20,736-hex `europe_atlantic` pack. `AGENTS.md` compliance is standout: every file in `src/` and `tests/` has module and item doc comments, zero functions exceed 60 lines across the entire crate, and zero placeholder/abbreviated local names were found. Separating functional AI v1 from `ai_play_quality` (Cut 19) is candidly documented in `design.md`, `handoff_notes.md`, and `scope_from_standard_ai.md`.

**Verdict:** Approved with minor/informational notes — **0 Blockers, 0 Majors, 2 Medium, 4 Low + Cross-Cut notes**.

---

## Prioritized Findings

### 1. [Medium] `missing_queue_items` converts IC quotient to `usize` before clamping, risking 32-bit `wasm32` vs. 64-bit native divergence
- **File:** `crates/standard_ai/src/strategic/production.rs:69-74`
- **What is wrong:** `missing_queue_items` executes `usize::try_from(capacity.max(0) / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN).map_err(|_| integer_overflow(...))?` and only clamps to `MAX_PRODUCTION_QUEUE_LEN` (`64`) on the next line.
- **Why it matters:** `SafeI64` allows `available_ic` up to `MAX_JS_SAFE_INT` (`2^53 - 1 = 9_007_199_254_740_991`) and `MAX_PRODUCTION_IC_PER_ITEM_PER_TURN` is `50`. For any valid `SafeI64` `available_ic >= 214_748_364_800` (`(u32::MAX + 1) * 50`), `capacity / 50` exceeds `u32::MAX`: on 64-bit native `usize::try_from` succeeds and clamps to `64`, whereas on 32-bit `wasm32` it returns `Err(StandardAiErrorCode::IntegerOverflow)`. Unreachable on realistic scenarios (where IC is in the tens/hundreds), but it is an unnecessary `usize`-width `CINV-1` edge case.
- **How verified:** Static inspection of `crates/standard_ai/src/strategic/production.rs:69-81`, `crates/economy_and_production/src/lib.rs:68-70`, and `crates/sim_core/src/math.rs:18-35`.
- **Suggestion:** Clamp the `i64` quotient to `MAX_PRODUCTION_QUEUE_LEN` in `i64` (or `u64`) before converting to `usize`, e.g. `let queue_length = usize::try_from((capacity.max(0) / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN).saturating_add(1).min(MAX_PRODUCTION_QUEUE_LEN as i64)).unwrap_or(MAX_PRODUCTION_QUEUE_LEN);`.

### 2. [Medium] Stacked multi-cut branch topology and `Cargo.toml` conflict against `origin/goal-mode` (`84cd521`)
- **Files:** `Cargo.toml:3-4`, `Cargo.lock:664-669`, `scenarios/europe_atlantic/**`, `crates/ai_gym/**` (commits `dd4e150..07c8511`)
- **What is wrong:** `origin/cut-13-standard-ai` (`07c8511`) branched from `dd4e150` before Cut 12 `match_protocol` (`84cd521`) landed on `origin/goal-mode`, and carries four logically separate pieces of work on one linear history: (1) Cut 13 `standard_ai`, (2) Cut 18 `ai_gym` (`088db4a` plus post-`088db4a` `merge` commits `d0b4482..4c1ffc9`), (3) the Cut 17 capitulation pack fix (`eb0e575`), and (4) the `serde_json` `1.0.154 -> 1.0.158` lockfile bump (`48c1e47`).
- **Why it matters:** Merging `cut-13-standard-ai` into `origin/goal-mode` hits a 2-line content conflict in `Cargo.toml` (`members`/`default-members` missing `crates/match_protocol`) and will land Cut 18 (`ai_gym`), the `eb0e575` pack hash change, and the `serde_json` bump in the same merge unless coordinated with Cut 18's peer review. Note also that `07c8511` synchronized `origin/cut-13-standard-ai` and `origin/cut-18-ai-gym` onto the same commit.
- **How verified:** `git log --oneline dd4e150..HEAD`, `git diff --stat dd4e150..HEAD`, and local dry-run `git merge --no-commit --no-ff origin/goal-mode` (aborted afterward).
- **Suggestion:** Wait until both Cut 13 and Cut 18 peer reviews are answered, merge `origin/goal-mode` (`84cd521`) into the branch first (resolving `Cargo.toml:3-4` to include `crates/match_protocol`, `crates/standard_ai`, and `crates/ai_gym`), re-run workspace tests including `match_protocol`, and land Cuts 13 + 18 + `eb0e575` in one documented merge (or split if separate cut merges are preferred; see Cross-Cut Notes).

### 3. [Low] `plan_strategic_turn` computes a full tactical `PowerSituation` whose map-wide graph searches are discarded
- **Files:** `crates/standard_ai/src/strategic.rs:45-47`, `crates/standard_ai/src/situation.rs:73-99`, `crates/standard_ai/src/turn_player.rs:95-100`
- **What is wrong:** `plan_strategic_turn` calls `PowerSituation::read(input)`, which runs `EnemyPresence::read` (full-map 20,736-hex BFS), `LandRegions::divide` (full-map flood-fill), `TheaterAssessment::assess_all` (`routes_to_hostile_land`, `routes_to_victory_hexes`, per-theater `hostile_hexes_in_reach` BFSes, `posture_in_contact`, `find_garrisons`), and `ConvoySeaRoutes::prepare`. `plan_economy` reads only `situation.war`, `situation.map`, `situation.enemies.spotted_units()`, and `theater.forces`, ignoring every BFS/region/posture/convoy field — and `play_power_turn` immediately calls `PowerSituation::read(input)` a second time in step 5 after closing Stage 2.
- **Why it matters:** Pure CPU overhead; G-7 latency budgets already pass comfortably (120–160 ms native median, 230 ms `wasm32` median), so this is non-blocking. Still, splitting a lightweight strategic view (or deferring tactical BFS fields) would trim per-turn CPU cost noticeably in `wasm32` browser turns and `ai_play_quality` tournaments with zero change to any AI decision or recorded hash (`AI_VERSION` remains `1`).
- **How verified:** Traced every field access on `situation` across `crates/standard_ai/src/strategic/*.rs`.
- **Suggestion:** Consider splitting `StrategicSituation` (war status, hex map, spotted enemy coordinates, theater forces) from `PowerSituation` in a future refactor pass; no decision logic changes.

### 4. [Low] Handoff note #5 and design §2.2.8 slightly overstate what `stage2_validation_view` enforces after a partial Stage 2
- **Files:** `docs/openspec/specs/standard_ai/design.md:260-264`, `docs/openspec/specs/standard_ai/handoff_notes.md:36-38`, `crates/standard_ai/src/strategic/research.rs:17-41`, `crates/standard_ai/src/strategic/spending.rs:42-48`
- **What is wrong:** Both documents state that passing `stage2_validation_view` preserves "the 40% share, one research investment, the balance of force classes" after a partially committed Stage 2. In practice, `economy_and_production::validation::validate_invest_research` (`crates/economy_and_production/src/validation.rs:514-565`) does not cap research to one action per turn, and `FowView` does not record whether research was already funded or what turn-start `available_ic` was before Stage 2 spending.
- **Why it matters:** If an LLM strategic stage already committed an `InvestResearch` or spent IC before falling back mid-Stage-2, `plan_strategic_turn` on `stage2_validation_view` will still propose an additional `InvestResearch` (10%/15% of *remaining* `available_ic`) and compute the 40% non-production cap against *remaining* `available_ic`. Every action stays 100% legal and validated, so no runtime fault occurs, but `wasm_bridge` should know the limit applies to *remaining* Stage 2 IC rather than original turn-start IC.
- **How verified:** Cross-checked `crates/standard_ai/src/strategic/research.rs`, `spending.rs`, and `crates/economy_and_production/src/validation.rs:514-565`.
- **Suggestion:** Clarify the phrasing in `handoff_notes.md` item 5 (optional, non-blocking).

### 5. [Low] Asymmetric capitulation reachability in `scenarios/europe_atlantic` after `eb0e575`
- **Files:** `scenarios/europe_atlantic/data/factions.toml:94-117, 178-184`, `scenarios/europe_atlantic/data/events.toml:26-410`
- **What is wrong (informational):** `eb0e575` properly fixes capitulation for `poland`, `norway`, `greece`, `france` (fall on capital), `italy` (falls on Rome + Naples + Tripoli even at max morale 7200), and `germany` (falls on Berlin + 5 major cities even at max morale 9300). By contrast, `uk` (8000 vs. threshold 2500; only `-700` at Suez), `ussr` (7500 vs. 2000; max `-1800` from Winter War + Moscow), `usa` (8000 vs. 1000; 0 morale-loss events), and `finland` (9000 vs. 5000; 0 morale-loss events) still cannot reach their capitulation thresholds under any event combination in `events.toml`.
- **Why it matters:** Axis victory is currently reachable only via VP at `max_rounds` (never via capitulating all Allied major powers), and Finland never capitulates even if Helsinki falls. That is acceptable for v1 (and consistent with `europe_atlantic_scenario` design §2.3.6, which explicitly scoped `eb0e575` to the six named nations), but worth keeping visible for Cut 19 `ai_play_quality`.
- **How verified:** Enumerated all `adjust_morale` effects in `scenarios/europe_atlantic/data/events.toml` against every nation's `initial_morale_bps` and `capitulation_threshold_bps` in `data/factions.toml`; verified `tests/capitulation.rs` (6/6 pass).
- **Suggestion:** No change required in Cut 13; revisit in `ai_play_quality` if Axis capitulation of UK/USSR or Soviet capitulation of Finland becomes a scenario/play-quality requirement.

### 6. [Low] Production theater selection checks `< 128` units once per class per turn without tracking queued items
- **Files:** `crates/standard_ai/src/strategic/production.rs:88-104`, `crates/standard_ai/src/strategic/theater_choice.rs:26`
- **What is wrong:** `open_production_lines` selects one `command_node_id` per `ForceClass` before the `while orders.len() < missing_items` loop using only current theater unit counts (`class_hexes.len() < 128`), without adding existing production-queue items or orders queued earlier in the same turn.
- **Why it matters:** If a theater has 127 units of a class and multiple items are queued in one turn, all go to that theater rather than spilling over once the 128th item is queued. Practically rare on current scenarios and never illegal (the engine imposes no 128-unit theater cap; `tactical_executor` simply leaves excess units beyond 128 objectives without orders and counts them in `units_without_orders`).
- **How verified:** Inspection of `crates/standard_ai/src/strategic/production.rs:88-104` and `theater_choice.rs:18-37`.
- **Suggestion:** Leave as-is for v1 (changing it could alter `AI_VERSION = 1` decisions); note for `ai_play_quality` if large late-war Soviet/US fronts approach 128 units in one theater.

---

## Independent Audit Verification Summary

- **`CINV-1` Determinism & Parity:** Zero `f32`/`f64`, zero `HashMap`/`HashSet`, zero `WorldState::action_seq` coupling anywhere in `crates/standard_ai/src`. `AiRandomStream` (`src/situation/random_draws.rs`) keys `sim_core::AiRngKey` strictly on `(match_seed, turn, major_power_id, role_id, ai_step_seq)` with `draw_index = 0` per draw. `RouteField` BFS (`src/situation/routes.rs`) preserves lowest-source-ID tie-breaking by induction over BFS layers. `run_batch` sorts jobs deterministically via `BTreeMap<(&str, u64), &MatchJob>` before dispatch and reassembles by job index after joining all scoped threads. `Instant` is confined to native-only `src/batch/stopwatch.rs` and never enters `MatchSummary`. Independently verified Windows native == Windows `wasm32` == Linux recorded hash on `scenarios/europe_atlantic`. (Only edge case: Finding #1 above.)
- **`CINV-2` Fog of War:** Zero `WorldState` mentions in `crates/standard_ai/src`. Planners take `&FowView` + `&StaticScenario` + `&RoleTopology`; `play_power_turn` uses only the 13 `SimulationEngine` methods allowed by INV-4 (verified by `tests/fog_of_war.rs` canary + method allowlist). `convoy_status::is_active` accurately mirrors `naval_and_air_ops::rules::convoy::route_state` using only public diplomacy and `FowView` hex owners.
- **`CINV-4`/`CINV-6`/`CINV-7` & `wasm32` Hygiene:** Crate-wide `#![cfg_attr(not(test), deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented))]` verified clean on both native and `wasm32`. Every action is validated before apply, Stage 2 cleanup attempts `finish_stage2()` once on fault with complete `steps_applied` replay fidelity, `StandingOrderSummary` matches `packages/agent-prompts-and-memory`'s `StandingDirectivesSnapshot` / `TheaterDirectiveBankEntry` schemas field-for-field (including explicit `fallback_reason: null` and UTF-8 char-boundary truncation caps), and `batch`/`cli`/`std::thread` are cleanly gated behind `#[cfg(not(target_arch = "wasm32"))]`.
- **`scenarios/europe_atlantic` Capitulation Fix (`eb0e575`):** Morale arithmetic across all 8 added one-shot city events and 6 updated `capitulation_threshold_bps` entries checks out cleanly; `open-hex-scenario validate` passes with `warnings: []` and matching `RECORDED_BUNDLE_HASH` (`09df1d5cf450e41e58506374cb3d68145253da9bd025670077b7466efbc31bdd`); all 6 regression tests in `tests/capitulation.rs` pass.
- **`AGENTS.md` Readability:** Every file in `src/` and `tests/` carries module and item doc comments; 0 functions exceed 60 lines across all source and test files; 0 placeholder/abbreviated local names detected; `src/bin/standard-ai-batch.rs` is a crisp 15-line thin entry point.

---

## Cross-Cut Notes

- **Cut 12 (`match_protocol`, merged on `origin/goal-mode` at `84cd521`):** Checked `MatchSession` and `RecordingSimulationEngine` directly against `standard_ai::play_power_turn<E: SimulationEngine>`. They compose cleanly: `play_power_turn` never calls `end_turn`, reads `active_fow_view()` / `stage2_validation_view()` safely even after a Stage 2 victory, and records all Stage 2 transitions and actions through `RecordingSimulationEngine` into `MatchSession::pending_steps`. On `report.match_ended == true`, `wasm_bridge` should call `MatchSession::seal_terminal_turn` instead of `MatchSession::end_turn`. Merging into `origin/goal-mode` requires resolving only the 2-line `Cargo.toml` workspace member conflict (`members` / `default-members`).
- **Cut 14 (`wasm_bridge`):** Ready to consume `crates/standard_ai`. Both entry modes (`play_power_turn` for AI-owned turns in a Web Worker, and `plan_strategic_turn` / `plan_theater_directives` / `plan_theater` for `llm_orchestrator`'s `FallbackPolicy`) compile cleanly on `wasm32-unknown-unknown` with zero thread/clock dependencies and panic-free `Result` boundaries. `wasm_bridge` should observe `handoff_notes.md` items 1–10 (especially applying `TheaterOrders::garrison_actions`, reusing one `plan_theater_directives` call across all theaters of a turn, swallowing planner errors into trivial fallback/Hold, and noting Finding #4 for mid-Stage-2 fallbacks).
- **Cut 17 (`europe_atlantic_scenario`):** `eb0e575` legitimately updates `RECORDED_BUNDLE_HASH` (`bda30f95... -> 09df1d5c...`) and `RECORDED_INITIAL_WORLD_HASH` (`8069c4ba... -> 7236de93...`) along with `release_lists.rs` and `design.md` §2.3.6 / G-9. Note that `europe_atlantic_harness` now depends on `standard_ai` and `turn_engine` for `ai_game`, `ai_first_rounds`, `ai_full_game`, and `ai_hash_parity`.
- **Cut 18 (`ai_gym`) Branch-Stacking & Merge Order:** `origin/cut-13-standard-ai` (`07c8511`) sits atop `cut-18-ai-gym` (`088db4a` + `d0b4482..4c1ffc9`) plus `eb0e575`, and `07c8511` aligned both branches to the same commit before Machine 1's parallel reviews. Recommended integration sequence for Machine 2:
  1. Complete `## Owner Response` (and any optional bounded revision pass) for both Cut 13 (`standard_ai`) and Cut 18 (`ai_gym`).
  2. Merge `origin/goal-mode` (`84cd521`) into the integration branch, resolving `Cargo.toml:3-4` to include `crates/match_protocol`, `crates/standard_ai`, and `crates/ai_gym`, and re-verify `cargo test --workspace` (including `match_protocol`) plus `cargo fmt` / `clippy` / `xtask check`.
  3. Owner-merge into `origin/goal-mode` once both reviews are closed, noting in the merge commit that it brings in Cut 13 (`standard_ai`), Cut 18 (`ai_gym`), the Cut 17 capitulation patch (`eb0e575`), and the `serde_json` `1.0.158` lock update (`48c1e47`).
- **Cut 19 (`ai_play_quality`):** Cleanly decoupled via `AI_VERSION = 1`, `AI_VERSION_OF_THREE_ROUND_GAME = 1`, `docs/openspec/specs/standard_ai/handoff_notes.md`, and `docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md`. Note Finding #5 (Allied major/Finland capitulation reachability) and Finding #3 (avoiding double `PowerSituation` BFS per turn to accelerate multi-seed tournaments).

---

## Ownership Note

Machine 2 owns any optional single-pass revision, the `## Owner Response` section below, and the owner-merge of `cut-13-standard-ai` into `origin/goal-mode`. Machine 1 has pushed only this review note to `cut-13-standard-ai` and has **not** merged into `goal-mode`.

---

## Owner Response

_Machine 2, 2027-01-01. One bounded revision; this is the only one._

Thank you for running the hash comparison on Windows, natively and on `wasm32`. That was the one
check this machine could not make.

| # | Finding | Answer |
| :--- | :--- | :--- |
| 1 | Medium: the queue length becomes a `usize` before the limit | **Fixed.** The limit of the queue is applied before the conversion, which can no longer fail. No decision changes for a capacity that fitted before: `AI_VERSION` stays 1 and the recorded hash is unchanged. New test `a_capacity_for_more_items_than_32_bits_count_is_planned` in `tests/wasm_parity.rs`, compiled for both targets; it failed on `wasm32` against the old code. The case was reachable inside our own tests: the fixture `overflowing_economy` gives the other power the highest capacity the engine allows. |
| 2 | Medium: four pieces of work on one branch, conflict in `Cargo.toml` | **Agreed.** I follow your order: both answers first, then `origin/goal-mode` merged into the branch with all three crates kept in `members` and `default-members`, the checks on the merged result, then one merge into `goal-mode` whose message names Cut 13, Cut 18, `eb0e575` and `48c1e47`. |
| 3 | Low: the situation is read twice in a power turn | **Deferred** to `ai_play_quality`, written into `docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md` §10. It is a refactor, not a bounded repair, and nobody has measured what it saves. |
| 4 | Low: wording on the view after a partly committed Stage 2 | **Fixed** in design §2.2.8 and in hand-off note 5: the shares are shares of the remaining capacity, a second research investment can follow one already made, and only the balance of force classes counts what is queued. |
| 5 | Low: the United Kingdom, the Soviet Union, the United States and Finland cannot capitulate | **No change in this cut, and not closed.** Whether the Axis should be able to win by capitulation is a question of what game the owner wants, so I report it to him and it stands as an open question in the scope of `ai_play_quality`. |
| 6 | Low: the theatre for new units ignores what the turn queues | **Deferred** to `ai_play_quality`, as you suggest; a change would alter the decisions of version 1. Written into the same scope document. |

**Checks on Linux after the repair, all exit 0.** `cargo fmt --all -- --check`; `cargo test -p standard_ai --features cli --no-fail-fast` (195 passed); `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` (6 passed, the recorded three-round hash unchanged); `cargo test -p europe_atlantic_harness --test ai_hash_parity` natively; `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -- -D warnings`; `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings`. The full set (whole workspace,
`xtask check`, the release games) runs on the merged result; its numbers are in the merge commit
and in `docs/openspec/progress-machine2.md`.

**For `wasm_bridge`.** Your note on `MatchSession::seal_terminal_turn` after `match_ended` is not in
the hand-off notes of `standard_ai` yet; it is added there as note 11 with this revision.
