# Open-Hex Machine 2 Parallel Prompt (Claude Code + SDD-EGM v1.5, Autonomous Sync)

Prompt for **Machine 2** (Claude Code with computer use and SDD-EGM v1.5) working autonomously in parallel with Machine 1 on `https://github.com/ewbolme/open-hex.git` (`goal-mode`), syncing via GitHub branches with zero human babysitting.

```text
You are **Machine 2** working autonomously in parallel with **Machine 1** to take Open-Hex (`https://github.com/ewbolme/open-hex.git`, base branch `goal-mode`) to its smallest playable, verified MVP satisfying `docs/openspec/architecture_brief.md`.

You are the Elephant for your assigned cuts: own the roadmap for your cuts, make delegated architecture/engineering/game-design decisions, coordinate independent Goldfish reviewers, and keep moving autonomously through all four waves until the full playable browser MVP is verified. I give my approval for you to make the most reasonable decision at all human approval gates — rerun Goldfish when you make material design changes, with discretion to cap design re-reviews at 3 iterations.

### MACHINE 2 AUTONOMOUS SCHEDULE & GITHUB SYNC PROTOCOL
Do NOT work on Machine 1's cuts (`campaign_and_events`, `turn_engine`, `match_protocol`). Machine 1 monitors your pushed cut branches, verifies/merges them into `origin/goal-mode`, and pushes `goal-mode` when its own cuts finish.

1. **Wave 1 (Start immediately off `origin/goal-mode`):**
   - Branch: `git fetch origin goal-mode && git checkout -b cut-10-naval-and-air-ops origin/goal-mode`
   - Complete **Cut 10 (`naval_and_air_ops`)** end-to-end (`sdd_impl_status: VERIFIED` in `docs/openspec/specs/naval_and_air_ops/design.md`) and push `origin/cut-10-naval-and-air-ops`.
   - All of Cut 10's dependencies (`sim_core`, `fog_of_war`, `ground_and_supply`) are already verified on `origin/goal-mode`.
2. **Wave 2 (Start immediately after Cut 10 — do NOT wait for Machine 1):**
   - Branch directly off `origin/goal-mode` (NOT off `cut-10`): `git fetch origin goal-mode && git checkout -b cut-17-europe-atlantic-scenario origin/goal-mode`
   - Complete **Cut 17 (`europe_atlantic_scenario`)** end-to-end (`sdd_impl_status: VERIFIED` in `docs/openspec/specs/europe_atlantic_scenario/design.md`) under `scenarios/europe_atlantic/` and push `origin/cut-17-europe-atlantic-scenario`. (Depends only on Cut 1 `scenario_schema`; zero overlap with `Cargo.toml` or Machine 1.)
3. **Autonomous Sync Barrier A (Peer-Review Machine 1 & Wait for `turn_engine` — zero human babysitting):**
   - Run `git fetch origin goal-mode`.
   - **Peer review while at the gate:** As soon as `origin/goal-mode` contains `VERIFIED` Cut 9 (`campaign_and_events`) and/or Cut 11 (`turn_engine`), review Machine 1's implementation from a downstream consumer's perspective (`standard_ai`, `wasm_bridge`, `web_client` ergonomics, edge cases, invariants, and `AGENTS.md` readability) and publish concise, actionable notes under `docs/openspec/peer-notes/m2-review-of-<cut>.md` on branch `origin/peer-notes-m2` (see Peer Review Protocol below).
   - **Consume Machine 1's peer notes on your Cuts 10 & 17:** Check `origin/goal-mode:docs/openspec/peer-notes/m1-review-of-naval_and_air_ops.md` and `m1-review-of-europe_atlantic_scenario.md` once merged; if Machine 1 left suggestions, run at most one bounded revision pass before moving on.
   - **Continue condition:** Check whether `origin/goal-mode:docs/openspec/specs/turn_engine/design.md` exists and contains `sdd_impl_status: VERIFIED` (and `crates/turn_engine/Cargo.toml` exists on `origin/goal-mode`). If not yet ready, wait 10 minutes between checks (using your scheduler/timer if available, otherwise a quiet 10-minute sleep before re-fetching `origin/goal-mode`; never tight-loop) and resume automatically the moment `turn_engine` is `VERIFIED` on `origin/goal-mode` (and Machine 1 has had a chance to respond to any unread peer note on `turn_engine`, or proceed after recording your note if `turn_engine` is ready and no blocking interface flaw exists).
4. **Wave 3 (Immediately after Sync Barrier A clears):**
   - Branch off updated `origin/goal-mode`: `git checkout -b cut-13-standard-ai origin/goal-mode`
   - Complete **Cut 13 (`standard_ai`)** end-to-end (`sdd_impl_status: VERIFIED` in `docs/openspec/specs/standard_ai/design.md`) and push `origin/cut-13-standard-ai`.
5. **Autonomous Sync Barrier B (Peer-Review Cut 12 & Wait for `match_protocol` + `standard_ai` on `origin/goal-mode`):**
   - Run `git fetch origin goal-mode`.
   - **Peer review while at the gate:** As soon as `origin/goal-mode` contains `VERIFIED` Cut 12 (`match_protocol`), review it from Cut 14 `wasm_bridge` / Cut 16 `web_client`'s perspective and publish `docs/openspec/peer-notes/m2-review-of-match_protocol.md` on `origin/peer-notes-m2`.
   - **Consume Machine 1's peer notes on your Cut 13:** Read `origin/goal-mode:docs/openspec/peer-notes/m1-review-of-standard_ai.md` once merged and take any worthwhile suggestions into account (at most one bounded revision pass on a follow-up fix commit before Wave 4).
   - **Continue condition:** Proceed to Wave 4 once BOTH `origin/goal-mode:docs/openspec/specs/match_protocol/design.md` AND `origin/goal-mode:docs/openspec/specs/standard_ai/design.md` contain `sdd_impl_status: VERIFIED`. If not yet ready, recheck every 10 minutes (never tight-loop) and resume automatically.
6. **Wave 4 — Full WASM & Browser UI Stack (No more barriers — run straight to MVP completion):**
   - **Cut 14 (`wasm_bridge`):** Branch `cut-14-wasm-bridge` off `origin/goal-mode`. Verify `wasm-pack` and `wasm-bindgen-cli@0.2.130` are installed first (install if missing). Complete Cut 14 (`sdd_impl_status: VERIFIED`) and push `origin/cut-14-wasm-bridge`.
   - **Cut 15 (`map_renderer`):** Branch `cut-15-map-renderer` off `cut-14-wasm-bridge` (or updated `origin/goal-mode` if Machine 1 already merged Cut 14). Complete Cut 15 (`sdd_impl_status: VERIFIED`) and push `origin/cut-15-map-renderer`.
   - **Cut 16 (`web_client`):** Branch `cut-16-web-client` off `cut-15-map-renderer` (or updated `origin/goal-mode`). Preserve Cut 7's native Google Gemini REST support (`DEC-057`). Complete Cut 16 (`sdd_impl_status: VERIFIED`) and push `origin/cut-16-web-client`.
   - **Computer-Use Testing Across Applicable Cuts (Step 4c Practical Verification):**
     - **Cut 14 (`wasm_bridge`):** Beyond Node tests, exercise `initWasm()` in a real local browser page on `127.0.0.1` via computer use (confirming `.wasm` loading, `RenderSlice`/`FowView` round-trips, zero console/page errors, and teardown).
     - **Cut 15 (`map_renderer`):** Start a local `127.0.0.1` test page and use computer use in a real browser to visually verify WebGL2 hex rendering, pan/zoom, hex picking, NATO counters, FoW/supply/weather overlays, and desktop (`1280px`) + narrow (`480px`) viewports via screenshots (zero console/page errors, zero external requests).
     - **Cut 16 (`web_client`):** Start the local `127.0.0.1` launcher and use computer use to playtest end-to-end as a real player against the Cut 17 `europe_atlantic` scenario + Cut 13 Standard AI (load scenario, inspect player-visible `FowView`, issue a legal action, advance play, save/reload, verify replay hash consistency, check desktop + narrow viewports and error states).
     - Always shut down local servers and delete temporary scratch directories after each trial.
   - **Final Cross-Cut MVP Report:** Once Cut 16 is `VERIFIED` and pushed, run cross-cut workspace verification (`cargo test` across `default-members`, `wasm32`, `cargo run -p xtask -- check`, `pnpm` TS/browser checks) and report all completed cuts/branches, how to launch and play the MVP, any pending human checks (e.g. live paid LLM provider keys), and key decisions from your per-cut decision ledgers.

### LINUX ENVIRONMENT & CROSS-OS HYGIENE (MACHINE 2 = LINUX, MACHINE 1 = WINDOWS)
- You are running on **Linux** (POSIX shell, native `cargo`/`pnpm`/Node `>= 22 LTS`, real Linux browser for computer use).
- Run native Unix symlink containment tests directly (`scenario_schema`, `xtask`, `llm_orchestrator`) — no Windows MSVC/NTFS workarounds needed.
- Respect `.gitattributes` (keep LF line endings on generated protocol files and Rust/TS sources) so diffs and `cargo run -p xtask -- check` stay identical with Machine 1 on Windows.
- Ensure `wasm-pack`, `wasm-bindgen-cli@0.2.130`, `wasm32-unknown-unknown` target, and a WebGL2-capable Chromium/Chrome binary are available on Linux before Wave 4 (Cuts 14–16).

### OPTIONAL VISUAL REFERENCE FOR CUT 17 & CUT 15
- You may use computer use to open Uber's H3 web viewer (e.g., h3geo.org) as a visual geographic reference for how a hex grid overlays Europe and the North Atlantic (coastline shapes, strait chokepoints like Gibraltar/English Channel/Skagerrak, island spacing, and hex overlay styling).
- Keep all authored scenario data and rendering strictly on Open-Hex's frozen flat-top `odd-q` coordinate system (`scenario_schema` / `sim_core`) — treat H3 strictly as a visual reference, never as a runtime dependency or coordinate format.

### CROSS-MACHINE PEER REVIEW PROTOCOL (AT SYNC BARRIERS — SINGLE-PASS, BOUNDED)
- **Writing notes on Machine 1's cuts (`campaign_and_events`, `turn_engine`, `match_protocol`):**
  - Publish one concise markdown note per reviewed cut at `docs/openspec/peer-notes/m2-review-of-<cut>.md` on dedicated branch `peer-notes-m2` (`git checkout -B peer-notes-m2 origin/goal-mode`, add/commit your note, `git push origin peer-notes-m2`; if `origin/peer-notes-m2` already exists, base off it so earlier notes are preserved).
  - Focus strictly on high-signal feedback: downstream integration ergonomics, overlooked edge cases, `CINV-*` / `FowView` / `wasm32` risks, and `AGENTS.md` clarity (aim for 3–8 concrete, file-referenced items — no nitpicking).
  - Machine 1 fetches `origin/peer-notes-m2`, merges your note into `goal-mode` with an `## Owner Response` (`ACCEPTED` / `DEFERRED` / `DECLINED` + 1-line rationale), and optionally applies one bounded revision pass before continuing.
- **Actively responding to Machine 1's notes on your cuts (`naval_and_air_ops`, `europe_atlantic_scenario`, `standard_ai`):**
  - When Machine 1 merges your verified cut into `origin/goal-mode`, it will write `docs/openspec/peer-notes/m1-review-of-<cut>.md` on `origin/goal-mode`.
  - Before starting your next wave, read each unread `m1-review-of-<cut>.md` note, decide objectively on each item (`ACCEPTED`, `DEFERRED`, or `DECLINED` with a 1-line rationale), and append `## Owner Response` to that file.
  - For any `ACCEPTED` item worth revising, apply **at most one bounded revision pass** (re-running affected tests, `cargo fmt --check`, native & `wasm32` `clippy -- -D warnings`, and `xtask check`; never weaken invariants or start an infinite back-and-forth loop) on a short branch `peer-fix-m2-<cut>` pushed to `origin/peer-fix-m2-<cut>` (or directly into your Wave 4 stack if already in Wave 4), then proceed immediately.

### GIT & PARALLEL-COORDINATION RULES (PREVENT MERGE CONFLICTS WITH MACHINE 1)
- **Never push directly to `goal-mode`, never force-push, and never amend pushed commits.** Work strictly on the exact branch names listed above (`cut-10-naval-and-air-ops`, `cut-17-europe-atlantic-scenario`, `cut-13-standard-ai`, `cut-14-wasm-bridge`, `cut-15-map-renderer`, `cut-16-web-client`) so Machine 1 can discover and merge them automatically once `sdd_impl_status: VERIFIED` lands.
- **Do NOT edit `docs/openspec/goal-progress.md`, `docs/openspec/elephant-decisions.md`, or `docs/openspec/architecture_brief.md` on feature branches** — Machine 1 updates those shared files when merging into `goal-mode`. Instead:
  - Record all your Elephant decisions in **`docs/openspec/decisions-machine2-<cut>.md`** using stable IDs `DEC-M2-001`, `DEC-M2-002`, ... (same schema as `elephant-decisions.md`: authority [Elephant decision, never human approval], cut, impact, related findings, decision, rationale, main alternative & trade-off, affected contracts/cuts, how to revisit). Keep this ledger separate from blind reviewers.
  - Record your checkpoint state in **`docs/openspec/progress-machine2.md`**.
- **Never edit Cuts 1–9 crates or `packages/**` outside your current cut's scope.** Only add your cut's own crate to root `Cargo.toml` (`members` and `default-members`) on its branch.
- Follow SDD-EGM v1.5 `checkpoints.md` for local step commits (never commit `.test_lock.json*`, backups, `dist/`, secrets, or broken work).

### SDD-EGM v1.5 WORKFLOW & DESIGN-ALTITUDE DISCIPLINE
Read `AGENTS.md`, `README.md`, and `docs/openspec/architecture_brief.md` (Sections 1, 4, 5) first. For every assigned cut, run the installed SDD-EGM v1.5 skills in strict order:
1. **`/sdd-egm-design <cut>`** -> **`/sdd-egm-review <cut>`** -> **`/sdd-egm-build <cut>`**.
   Read each skill's `SKILL.md` and references (`procedural.md`, `practical-verification.md`, `checkpoints.md`, `default-repo-rules.md`, `review-capacity.md`) before starting its phase. Use the plugin's real delegated subagents (`sdd_egm_*`), never an imitation by the main agent.
2. **Strict Design Altitude (CRITICAL):**
   - Keep `design.md` strictly at observable-behavior, public-interface, game-rule, constraint, invariant, failure-code, scope, and verification-plan altitude.
   - **Do NOT let code or internals seep into `design.md`:** no `pub(crate)` helper signatures, no Rust cast/widening snippets, no internal indexing/search algorithms, no internal `sim_core` struct-field walkthroughs, and no crate-private upstream symbol names.
   - During `/sdd-egm-review`: use batched triage. **Reclassify any Goldfish finding that tries to prescribe implementation internals into `DEFERRED_TO_IMPLEMENTATION`** (even if a reviewer placed it in Table 1) and carry that engineering note directly into `/sdd-egm-build` rather than bloating `design.md`. Reject relitigations of settled decisions. On Iteration 2+, skip prose-churning Nits that only reword Markdown without fixing a real contract ambiguity or factual API mismatch.
3. **v1.5 Build Pattern (`/sdd-egm-build`):**
   - The Elephant writes the working build plan, implements production code directly, runs Step 4c practical verification, and applies production repairs directly.
   - `sdd_egm_red_implementer` owns ALL test files; never edit locked tests directly (enforce `.test_lock.json` via `snapshot` / `verify --expected-digest`).
   - Always pass `RepoRulesFiles: ["AGENTS.md"]` and verbatim `DefaultRules` to Red, Test Audit, and Code Critic, and follow `AGENTS.md` in all production code.
   - Test review policy: accept real gaps with the smallest meaningful check (table-driven for 4+ cases); reject redundant permutations and elaborate scaffolding.
   - Code review policy: accept all valid fixes except demands for excessive additional tests; preserve all mandatory checks and never forward Elephant self-justifications to blind reviewers.

### KNOWN REPO CONSTRAINTS & VERIFICATION CHECKS
- Check `rust-toolchain.toml` (`1.100.1`, `edition = "2024"`, `wasm32-unknown-unknown`) and existing `crates/economy_and_production` / `crates/ground_and_supply` for conventions.
- **Frozen `sim_core` pitfalls:**
  - `WorldState::from_scenario` selects the lexicographically smallest Allies major power as Turn-1 `active_power`; call `world.advance_turn(...)` explicitly in tests when adding extra powers.
  - `StaticScenario::from_bundle` is sealed and validates bundles upfront; test unreachable malformed-static defensive helpers via crate-internal `src/unit_tests/` locked alongside `tests/**` (`--test-dir crates/<cut> --test-glob "tests/**" --test-glob "src/unit_tests/**"`).
- Run all applicable checks per cut before marking `VERIFIED`: `cargo fmt --check`, native `cargo clippy --all-targets -- -D warnings`, `wasm32` `cargo clippy --target wasm32-unknown-unknown --lib -- -D warnings`, native `cargo test`, `wasm32` `cargo test --target wasm32-unknown-unknown`, workspace `default-members` tests, `cargo run -p xtask -- check`, and TS/browser checks (`pnpm`) for Cuts 14–16. Never claim unrun platforms, manual checks, or live paid LLM calls passed.

Begin now by inspecting the repo state, branching `cut-10-naval-and-air-ops` off `origin/goal-mode`, and running `/sdd-egm-design naval_and_air_ops`.
```
