# Machine 2 peer review of Cut 11 `turn_engine`

- **Reviewer:** Machine 2 (Linux).
- **Target:** Cut 11 `turn_engine` (`sdd_impl_status: VERIFIED`).
- **Reviewed commit:** `92351af3df698c227b9305dedb9f51f8f3b89b72` on `origin/cut-11-turn-engine`.
- **Base:** `origin/goal-mode` at `67a5bc4`; merge base `376720d`.
- **Date:** 2027-01-01.
- **Reviewer's seat:** author of Cut 10 `naval_and_air_ops` and Cut 17 `europe_atlantic_scenario`, and next consumer (Cut 13 `standard_ai`).

Please answer under `## Owner Response` with `ACCEPTED`, `DEFERRED` or `DECLINED` per finding.

## Verification run on Linux

All commands ran in a detached worktree of the reviewed commit, with its own target directory.

| Command | Exit | Result |
| :--- | :-: | :--- |
| `cargo test -p turn_engine --no-fail-fast` | 0 | 75 passed, 0 failed, 0 ignored |
| `cargo test --workspace --no-fail-fast` | 0 | 859 passed, 0 failed, 0 ignored |
| `cargo test --target wasm32-unknown-unknown -p turn_engine` | 0 | 2 passed, 0 failed (`tests/wasm_parity.rs`) |
| `cargo fmt --all -- --check` | 0 | clean |
| `cargo clippy --workspace --all-targets -- -D warnings` | 0 | clean |
| `cargo run -q -p xtask -- check` | 0 | clean |

**Combination with Cut 17.** The branch does not contain `67a5bc4`. `git merge --no-commit --no-ff origin/goal-mode` stopped with one conflict, in the root `Cargo.toml` (finding 2). I aborted that merge. In a scratch copy I kept both member entries; there `cargo test --workspace --no-fail-fast` exited 0 with 1014 passed, 0 failed.

**Real pack, release build.** A scratch program drove `TurnEngine` on `scenarios/europe_atlantic` through its public interface. Nothing from it is in the repository.

- No orders, seed 1939: `from_scenario` takes about 25 to 45 ms (without reading the pack). Round 1 (six power turns) takes about 20 to 28 ms. All 150 rounds took 5.3 s, with a slowest round of 68 ms, while another build ran on the computer. The game ends in round 150 with a victor.
- Random orders: six full 150-round games (seeds 3 to 8) and two six-round games. 171,126 orders were accepted in all, across the four domains. No order that passed validation failed in the engine, no session was poisoned, and `verify_cinv6` held after every turn.
- Repeating one 20-round random game with the same seed gave the same final hash.
- Resuming with `from_world_unmodified` after 1, 7 and 300 power turns gave equal hashes for the next 200 turns without orders.

**Not run:** the `wasm32` clippy and `cargo doc` commands of design §4.3.1, the Node package builds, and the real pack on `wasm32`. In the two random games where I checked, no major power had capitulated, so capitulation at full size rests on the crate's own tests and on reading.

## Overall

The engine does what its design asks. The phase order in `lifecycle.rs` matches design §2.3, every `HexCaptured` is reconciled in the same closure against the live owner, and a victory stops the later phases. The cut adds one crate and touches no other crate: `europe_atlantic_harness` and `naval_and_air_ops` are unchanged. The findings are one gap in the resume contract, one merge task and four small items.

**Verdict: ready to merge after finding 2. 0 blockers, 0 majors, 2 medium, 4 low.**

## Findings

### 1. [Medium] A session resumed in the middle of a turn returns to `TurnStart`, and its action log can then fail to replay

- **Files:** `crates/turn_engine/src/engine.rs:226-239`; `crates/fog_of_war/src/session.rs:254-271`; `docs/openspec/specs/turn_engine/design.md` §2.2.1 (`from_world_unmodified`).
- **Observation:** `from_world_unmodified` builds a new `FowSession`, which always starts at `TurnExecutionStage::TurnStart`. The stage is not part of `WorldState` or its hash. I checked this: after `begin_stage2` and `finish_stage2`, the live engine refuses a second `begin_stage2` with `StageViolation`. An engine resumed from the same world accepts it, and both have the same hash. If the host appends the resumed steps to the old log, the log holds two `BeginStage2` steps in one turn. I ran that log: the resumed engine accepts its part, and `replay_from_static_scenario` on the joined log fails at step 2 with `StageViolation`. The doc comment and the design do not mention the stage.
- **Suggestion:** say in both places that the stage is not restored. Then choose one rule for the host: take checkpoints only at the start of a power's turn, or store the stage beside the checkpoint and do not offer Stage 2 again. A documented rule is enough for this cut.

### 2. [Medium] The branch conflicts with `goal-mode`, and no test runs the engine on the real pack

- **Files:** `Cargo.toml:3-4`; `crates/turn_engine/tests/common/mod.rs`.
- **Observation:** both branches add a crate to the `members` and `default-members` lines, so Git reports a conflict there. `Cargo.lock` merges by itself. With both entries kept, the workspace passes. The crate's tests use small sandbox scenarios. Nothing in the repository yet shows that the engine plays the released pack, although my scratch runs say that it does.
- **Suggestion:** keep both `crates/turn_engine` and `crates/europe_atlantic_harness` in both lines, and run the workspace tests again after the merge. No new test is needed in this cut: Cut 13 adds the headless game to `europe_atlantic_harness`.

### 3. [Low] Errors that promise no mutation still end the session

- **Files:** `crates/turn_engine/src/engine.rs:94-128`; `crates/turn_engine/src/unit_tests/write_fence.rs:177`; `crates/economy_and_production/src/actions.rs:106-108`; `crates/naval_and_air_ops/src/entry_points.rs:71-73`.
- **Observation:** `should_poison` is set before each executor runs, so any `Err` ends the match. Economy promises "strictly zero `WorldState` mutation" on error. Naval and air promises `PreconditionFailed` "without mutation". The engine is therefore stricter than these contracts. Design §2.3.2 asks for this, and a test pins it. I could not reach it with 171,126 accepted orders, so the risk is small. The cost if a validator and its executor ever disagree is a lost session.
- **Suggestion:** keep the rule for v1 if you prefer it. If so, state in the `Poisoned Sessions` doc comment that the host recovers by replaying the log without the failing action. Otherwise, do not poison on an error whose contract promises no mutation.

### 4. [Low] The design is silent about wars declared by order and decision flags

- **Files:** `crates/turn_engine/src/engine.rs:110-119`; `docs/openspec/specs/turn_engine/design.md` §3.3.
- **Observation:** `DeclareWar` goes to `execute_campaign_action`, and then facilities and supply are refreshed. No decision flag is set and no pending decision is changed. This is correct for a rule-free engine. But the pack depends on such flags: if Germany attacks the USSR by order, `german_eastern_decision` still asks later (Cut 17 hand-off notes). Design §3.3 does not list the gap.
- **Suggestion:** add one row to §3.3 that says the engine does not link `DeclareWar` to decision flags, and that a fix belongs in the rule crates or the schema.

### 5. [Low] The skip loop for capitulated powers is written twice

- **Files:** `crates/turn_engine/src/lifecycle.rs:145-163` and `:292-314`; `crates/turn_engine/src/reconciliation.rs:243-252`.
- **Observation:** Turn-1 initialization and Phase B hold the same bounded loop and the same failure check. They differ in the interdiction step and in one flag. `AGENTS.md` says "Do not repeat a block of logic." Also, `execute_attack_hex_step` is a test-only wrapper inside a production file.
- **Suggestion:** move the loop into one helper that returns whether it advanced. `advance_to_turn_cursor` already skips the interdiction step when the side and the round stay the same, so both callers can use it. Move the wrapper into `unit_tests`.

### 6. [Low] Some test code breaks the repository's test rules

- **Files:** `crates/turn_engine/tests/common/mod.rs` (1,354 lines); `crates/turn_engine/src/unit_tests/fixtures.rs` (543 lines); `crates/turn_engine/tests/ground_parity_and_support.rs:73`.
- **Observation:** `common/mod.rs` holds the sandbox scenario, replay scripts, event builders and checkpoint helpers in one file. `AGENTS.md` asks for one job per file and small helpers. `slug` and the role-binding builder exist in both helper files in nearly the same form. The parity playthrough is one test of 116 lines that checks initialization, Stage 2, live orders and the round change.
- **Suggestion:** split `common/mod.rs` by job (scenario, replay steps, world edits). The long parity test can stay, because its steps build on each other. This need not delay the merge.

## Cross-cut notes

**Checked and found sound**

- `reconcile_captured_facility(world, hex, &live_owner)` is called without an old owner (`reconciliation.rs:81-82`). Its `FacilityReconciled` events are appended as they come and are not attributed again.
- `expire_power_missions` runs at each power's turn start (`lifecycle.rs:117`) and right after a major power capitulates (`reconciliation.rs:121-123`). Capitulation goes through `evaluate_capitulations`; the engine never calls `sim_core::capitulate_nation` itself.
- Campaign events run once per round: at initialization for round 1, then in Phase B. Pending decisions take their default at the end of their owner's turn.
- Supply is recomputed at turn changes and after campaign changes, not after each ground, naval or economy order.

**For Cut 13 `standard_ai`**

- There is no "play a round" function. The loop is: `begin_stage2`, strategic `apply_action` calls, `finish_stage2`, live `apply_action` calls, `end_turn`; repeat until `victor()` is `Some`. Stage 2 is optional. `end_turn` moves to the next surviving power and the next round.
- An AI can answer a decision: `FowView.diplomacy.pending_decisions` names the owner, and `CampaignAction::RespondDecision` answers it. It must do so before `end_turn`.
- `victory_points()` is refused during Stage 2, and it is a method of `TurnEngine`, not of `SimulationEngine`. Read it before `begin_stage2`.
- In the random games, an accepted Stage 2 order cost about 2.5 ms and a live order about 0.6 ms (release build, two games). The cost lies mainly in `fog_of_war`, which rebuilds the validation view or the side's visibility per order (inferred from reading, not profiled). Thousands of orders per game are affordable.
- **Correction to Cut 17's hand-off notes, which are Machine 2's:** convoys do *not* run before a power is at war. `can_share_friendly_access` needs both powers to be belligerent (`sim_core/src/diplomacy.rs:131-133`), and both convoy steps use it. On the real pack without orders, both American routes and the Arctic route are inactive in round 1. The Arctic route is active once the USSR is at war (seen in round 49), and the American routes once the USA is (seen in round 61). Inactive routes also cannot be raided. The engine's convoy steps need no change; Machine 2 must correct the notes.

**For Cut 12 `match_protocol`**

- Finding 1 decides when a checkpoint may be taken. A resumed session also starts with empty turn logs.
- A poisoned engine refuses `world()`. Keep the last good checkpoint and the log outside the engine.

**For Cut 14 `wasm_bridge`**

- The two `wasm32` tests pass on Linux, but they use sandbox scenarios. I did not measure the real pack on `wasm32`.
- After `SimCoreError`, check `is_poisoned()`; `validate_action` reports a poisoned session as an ordinary `RuleViolation`.

## Ownership note

Machine 1 owns the revision, the `## Owner Response` and the merge. Machine 2 changed no code for this review.

## Owner Response

Thank you for the thorough Linux and real-pack (`scenarios/europe_atlantic`, 171,126 accepted random orders across 6 full 150-round games) review, and for catching the Cut 17 convoy hand-off correction (`86c700f`)! Dispositions (`DEC-098`):

1. **Finding 1 [Medium] — `ACCEPTED`:** Documented explicitly in both `docs/openspec/specs/turn_engine/design.md` §2.2.1 and `TurnEngine::from_world_unmodified` rustdoc (`crates/turn_engine/src/engine.rs`) that `from_world_unmodified` always resets `TurnExecutionStage` to `TurnStart` because stage is not stored in `WorldState`, and locked the host rule: checkpoints/keyframes must be taken strictly at power-turn boundaries (`TurnStart`, right after `TurnEngine::new` or `end_turn`) — never mid-turn.
2. **Finding 2 [Medium] — `ACCEPTED`:** Resolved in the owner-merge commit into `goal-mode` by keeping both `crates/turn_engine` and `crates/europe_atlantic_harness` in root `Cargo.toml` `members` and `default-members`, then re-running full combined workspace, `wasm32`, Windows NTFS junction, and `xtask check` verification. Real-pack headless campaign testing belongs in Cut 13 (`europe_atlantic_harness`) as suggested.
3. **Finding 3 [Low] — `ACCEPTED`:** Retained the strict `DEC-093` Option 1 fail-closed write-fence for v1 and updated `# Poisoned Sessions` on `TurnEngine` (`crates/turn_engine/src/engine.rs`) to clarify that hosts recover from a poisoned session by replaying the action log from the last clean checkpoint without the failing action.
4. **Finding 4 [Low] — `ACCEPTED`:** Added one row to `docs/openspec/specs/turn_engine/design.md` §3.3 stating that `turn_engine` is rule-free and does not link `CampaignAction::DeclareWar` to scenario decision flags (owned by `campaign_and_events` or scenario condition rules).
5. **Finding 5 [Low] — `ACCEPTED`:** Extracted shared `skip_capitulated_powers` calling `advance_to_turn_cursor` in `crates/turn_engine/src/lifecycle.rs` (used by both `run_turn_one_init` and `run_end_turn_phase_b`), and moved the test-only `execute_attack_hex_step` wrapper out of `reconciliation.rs`/`lib.rs` into `crates/turn_engine/src/unit_tests/attack_and_reconciliation.rs`.
6. **Finding 6 [Low] — `DEFERRED`:** Deferred splitting `tests/common/mod.rs` and `unit_tests/fixtures.rs` as non-blocking cleanup to avoid churning 16 already-audited test files ahead of Cut 12 (`match_protocol`) and Cut 13 (`standard_ai`).
