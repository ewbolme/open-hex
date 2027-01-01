---
sdd_report_id: TAR-standard_ai
sdd_subsystem_id: standard_ai
review_dispatch: "batch; peak 4/4; eligible 4; none (results delivered grouped)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/europe_atlantic_harness/tests/ai_first_rounds.rs
  - crates/standard_ai/tests/advance_orders.rs
  - crates/standard_ai/tests/common/catalog.rs
  - crates/standard_ai/tests/common/mod.rs
  - crates/standard_ai/tests/common/scenario.rs
  - crates/standard_ai/tests/common/standing_orders.rs
  - crates/standard_ai/tests/directives.rs
  - crates/standard_ai/tests/garrison_orders.rs
  - crates/standard_ai/tests/ground_orders.rs
  - crates/standard_ai/tests/match_records.rs
  - crates/standard_ai/tests/naval_orders.rs
  - crates/standard_ai/tests/posture_boundaries.rs
  - crates/standard_ai/tests/standing_order_summary.rs
  - crates/standard_ai/tests/strategic_candidates.rs
  - crates/standard_ai/tests/strategic_industry.rs
  - crates/standard_ai/tests/strategic_refit.rs
  - crates/standard_ai/tests/tool_arguments.rs
  - crates/standard_ai/tests/tool_output.rs
  - crates/standard_ai/tests/turn_player.rs
  - crates/standard_ai/tests/turn_player_faults.rs
  - crates/standard_ai/tests/wartime_economy.rs
  - crates/standard_ai/tests/wasm_parity.rs
---

# Test Audit Report: `standard_ai`, iteration 2 (Red phase, re-audit after repairs)

## Audit Summary

**Verdict: CHANGES_REQUESTED.** 1 Blocker, 4 Major, 6 Nit.

* **Fix before Green:** TEST-034 (Blocker) and TEST-035 can reject code that follows the design. TEST-035 can be settled by one clause in `design.md` §2.3.1 or by loosening the test. It is not a Blocker, so it is not escalated as a spec conflict.
* **Coverage gaps:** TEST-036 to TEST-038 are cases where a wrong implementation would still pass.
* **Iteration 1 findings:** 27 resolved, 4 partial, 1 honored as decided, 1 open. The iteration 1 Blocker is closed.
* **Where the active findings are:** all 5 Blocker and Major findings are in code changed in this round. None is an `[EARLIER-ROUND MISS]`. One Nit (TEST-040) is.
* **Audit integrity:** compacted agents: none. Unknown compaction status: none. 22 files were cleanly audited in full this round (listed in the front matter).
* **Basis:** static reading only. Nothing was compiled or run. The production files are failing stubs, so "passes" means that a finished implementation would pass.
* **Numbering:** new findings start at TEST-034. TEST-032 and TEST-033 are still open and keep their IDs.

Tier notes:

* `sdd-egm-code-auditor-eval-rigor`: 🟢 FAST_PASS: No eval files to audit.
* `sdd-egm-code-auditor-practical-verification`: run again because the design was amended. The verification strategy is proportionate, and the amendments need no new practical trial.
* 🟢 FAST_PASS (Carryover): `ai_hash_parity.rs`, `planner_errors.rs` and `strategic_research.rs` are unchanged and had no finding in iteration 1.
* `ai_first_rounds.rs` is compiled out on `wasm32`, so the real-pack `wasm32` hash (G-3, §2.2.7) rests on the unchanged `ai_hash_parity.rs`. That file was not re-opened in this round.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
|---|---|---|---|---|
| TEST-034 | 🔴 Blocker | test-fidelity | `turn_player_faults.rs:185-199` | Live-view fault test rejects a compliant turn player |
| TEST-035 | 🟡 Major | test-fidelity | `wartime_economy.rs:71-80` | Exact queue length fixes a rounding the design leaves open |
| TEST-036 | 🟡 Major | test-rigor | `naval_orders.rs:406-415` | Free task force rule tested only with one-ship fleets |
| TEST-037 | 🟡 Major | test-rigor | `match_records.rs:371-395` | Per-power activity can be credited to the wrong power |
| TEST-038 | 🟡 Major | test-rigor | `posture_boundaries.rs:105-106` | Reach never tested where land route exceeds straight distance |
| TEST-032 | 🟢 Nit | practical-verification | Build plan, item 4 | Node trials do not say how Node reaches Rust |
| TEST-033 | 🟢 Nit | practical-verification | Build plan, items 2a, 2b, 5 | Full-heuristics cost reading not tied to tuning or record |
| TEST-039 | 🟢 Nit | test-rigor | `tool_output.rs:143-154` | Closing line may count games under the wrong heading |
| TEST-040 | 🟢 Nit | test-rigor | `naval_orders.rs:390-402` | [EARLIER-ROUND MISS] Raid reach is tested far from its limit |
| TEST-041 | 🟢 Nit | test-maintainability | `tool_output.rs:124,183` | Two assertions hide behind a discarded return value |
| TEST-042 | 🟢 Nit | test-maintainability | `directives.rs:205-239` | Block that narrows the role topology is written twice |

## Blocker

### [🔴 Blocker] TEST-034: The live-view fault test rejects a turn player that uses the view returned by `finish_stage2`
* **Location**: `crates/standard_ai/tests/turn_player_faults.rs:185-199` (`an_error_of_the_turn_player_in_the_live_stage_is_an_engine_fault`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  for call in [EngineCall::ActiveFowView, EngineCall::ApplyAction] {
      let fault = single_fault(call, TurnExecutionStage::LiveExecution, 0);

      let (mut engine, error) = play_bundle_with_fault(lone_garrison(), fault);

      assert_eq!(error.code, StandardAiErrorCode::EngineFault, "{call:?}");
  ```
* **What's Wrong**:
  1. The game starts in `TurnStart`. The test assumes that the first `active_fow_view` call in `LiveExecution` belongs to the turn player.
  2. The design does not require that call. §2.2.4 step 5 says only "on the view as it now stands", and `finish_stage2` already returns that view. §2.2.4 names `active_fow_view` for step 5 only in the victory case.
  3. A player may keep the returned view, apply the garrison action and call the executor. The injected fault then hits the executor's first `active_fow_view` call. §2.5 requires `TacticalFault` for that, so the `EngineFault` assertion fails on compliant code.
  4. The case was added for TEST-019. The behaviour it asks for is right; only the entry stage is wrong.
* **How to Fix**:
  1. Run the `ActiveFowView` case on an engine that is already in `LiveExecution` on entry. Steps 2 and 4 are then skipped, and step 3 must read the live view itself, so the first call always belongs to the turn player.
  2. Keep the `ApplyAction` case as it is. The garrison action is always the first live action there.
  3. `engine_in_stage` (`turn_player.rs:33-43`) already builds such an engine. Move it to `tests/common` rather than copying it.
  4. Use the same entry stage for the `ActiveFowView` row of `an_error_without_a_closed_stage_warns_of_an_unusable_session` (`:208-212`). That row passes either way, but only because the executor may fail instead.

## Major: tests that may reject correct code

### [🟡 Major] TEST-035: The exact wartime queue length fixes a rounding that the design leaves open (SPEC_AMBIGUITY)
* **Location**: `crates/standard_ai/tests/wartime_economy.rs:71-80` (`the_wartime_queue_is_sized_from_the_capacity_that_is_left`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let items_for = |capacity: i64| {
      usize::try_from(capacity / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN + 1).expect("item count")
  };
  ```
* **What's Wrong**:
  1. §2.3.1 fills the queue to the length the available capacity "can work on in one turn", plus one. It does not say whether an item that gets only part of the per-item maximum counts.
  2. The test rounds down. A planner that counts the partly funded item proposes one more. With a maximum of 50 per item and 310 capacity left, that planner gives 8 items and the test demands 7.
  3. The two readings agree only when the remaining capacity is an exact multiple of the maximum, which the fixture does not ensure.
  4. The exact comparison came with the TEST-001 repair. The remaining capacity of this fixture was not computed, so whether the two readings differ here is not known.
* **How to Fix** (choose one):
  1. Preferred: add one clause to §2.3.1, for example "counting only items that can get the engine's full per-item spending", and keep the test.
  2. Otherwise accept both the rounded-down and the rounded-up length, and assert that both are below the length for the whole capacity. TEST-001 stays closed.

## Major: coverage gaps

### [🟡 Major] TEST-036: The amended rule for a free task force is tested only with one-ship fleets and nothing in port
* **Location**: `crates/standard_ai/tests/naval_orders.rs:406-415` (`an_unsuitable_ship_gets_no_duty`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor` (`sdd-egm-code-auditor-practical-verification` noted the first gap too)
* **Verbatim Evidence**:
  ```rust
  let mut at_sea = two_seas(24);
  add_task_force(&mut at_sea, "transports", TRANSPORT, UK_MAIN, at(4, 5));

  for (case, bundle) in [("in port", in_port), ("at sea", at_sea)] {
      assert_eq!(orders_of_uk_main(bundle), [], "{case}");
  ```
* **Coverage Gap**: §2.3.2 says a task force is free when it holds at least one suitable ship, and that port ships are assembled only when no free task force is at sea. Two wrong planners pass every naval test.
  1. One that skips assembly whenever any task force with a sea route is at sea. A transport fleet then blocks the escort duty for good.
  2. One that requires every ship to be suitable, or reads only the first ship. `add_task_force` always builds a fleet of one ship.
* **Recommended Tests**: add two cases on `two_seas_without_hostile_route()`.

  | Input | Expected Result |
  |---|---|
  | Transport fleet at `(4, 5)` and a destroyer in Plymouth | `only_assembly` returns the destroyer |
  | One fleet at `(4, 5)` with a transport and a destroyer, the transport first by identifier | Escort mission on `ALLIED_ROUTE` |

### [🟡 Major] TEST-037: Per-power activity can be credited to the wrong power (rest of TEST-006)
* **Location**: `crates/standard_ai/tests/match_records.rs:371-395` (`a_record_adds_up_the_reports_of_its_power_turns`), also `:117-163`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let by_hand = totals_of_reports(war_with_refusals(), 2);
  assert!(by_hand.dropped_candidates > 0, "{by_hand:?}");
  assert!(by_hand.degraded_objectives > 0, "{by_hand:?}");
  ```
* **Coverage Gap**:
  1. This is the only test that compares attacks per power, and it has no premise that any attack happens. If neither power attacks, or both attack equally often, a runner that swaps the two powers passes.
  2. `production_orders` and `research_investments` are compared only as sums over both powers, plus `> 0` for each, so swapped counts pass.
  3. G-4 is judged on these per-power numbers.
* **Recommended Tests**:
  1. Assert that the two entries of `by_hand.ground_attacks` differ. If they do not in this fixture, use `short_war()` for the attack comparison, where Britain must attack.
  2. Add production orders and research investments per power to `ReportTotals`, counted from `report.steps`.

### [🟡 Major] TEST-038: Reach is never tested where the land route is longer than the straight distance (rest of TEST-008)
* **Location**: `crates/standard_ai/tests/posture_boundaries.rs:105-106` (`posture_changes_exactly_at_the_limits_of_the_table`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("hostile hex at the reach", berlin_at(reach), Offensive),
  ("one hex beyond it", berlin_at(reach + 1), Balanced),
  ```
* **Coverage Gap**:
  1. §2.3.2 defines reach as a land route of at most 8 hexes. On this open map the route length equals the straight distance.
  2. The water tests in `directives.rs` and `ground_orders.rs` cut the target off completely.
  3. A planner that checks straight distance of at most 8 and, separately, that some land route exists passes all of them. It would report wrong postures, capture targets and `land_contact` on real coastlines.
* **Recommended Tests**: derive or assert the route length from `LAND_REACH_DISTANCE`, so that a tuning change shows up as a fixture failure.

  | Input | Expected Result |
  |---|---|
  | `berlin_at(5)` (unit at `(10, 0)`) with sea on `(13, 0)` to `(13, 2)`: straight distance 5, land route 9 through `(13, 3)` | `Balanced` |

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
|---|---|---|---|
| TEST-032 | Build plan, item 4 | A Node program alone cannot time a `wasm32` power turn or obtain a real standing-order summary. The iteration 1 disposition says the note was taken into the plan, but the plan text audited here does not contain it. | Add a throwaway release-built `wasm32` shim in the scratch directory that runs the first rounds, lets Node time each power turn and returns one report's summary for the validator. |
| TEST-033 | Build plan, items 2a, 2b and 5 | The full-heuristics cost reading is not placed before tuning (§1.3). Scratch output is deleted and the plan does not say what is kept. | Read median and worst power-turn time with full heuristics before tuning starts, and write the figures to the verification log (§4.3.3). |
| TEST-039 | `crates/standard_ai/tests/tool_output.rs:143-154` (`the_closing_line_counts_the_games_by_their_end`) | The "stopped" and "failed" cases accept any line with two fives, so counting failures as stopped games passes, as does swapping the victories of the two sides. | Keep the closing lines of the "stopped" and "failed" runs and assert that they differ. |
| TEST-040 | `crates/standard_ai/tests/naval_orders.rs:390-402` (`a_hostile_route_beyond_the_raid_reach_is_left_alone`) | [EARLIER-ROUND MISS] The cases lie 12 and 36 hexes from the route and the limit is 24, so a limit of 15 or 30 passes. The port branch has no "beyond" case. | Place the submarine at exactly `CONVOY_RAID_REACH_DISTANCE` from the route's nearest hex, and at one hex more. |
| TEST-041 | `crates/standard_ai/tests/tool_output.rs:124,183` (helper `numbers_besides`, `:75-85`) | The return value is discarded and the only check is a `panic!` inside the helper, so the lines look removable. | Add a documented `assert_shows_numbers(line, &numbers)` and use it at both sites. |
| TEST-042 | `crates/standard_ai/tests/directives.rs:205-214,231-239` | The setup that narrows the British roles is copied, changing only the `retain` predicate (`AGENTS.md`: do not repeat a block of logic). Borderline. | Replace `engine_topology` with one helper that takes the predicate and returns the narrowed `RoleTopology`. |

## Prior-Finding Closure

| Prior ID | Status | Evidence |
|---|---|---|
| TEST-001 | RESOLVED | `wartime_economy.rs:74-80` asserts the exact count and that it is below the whole-capacity count. See TEST-035 on rounding. |
| TEST-002 | RESOLVED | `match_records.rs:85-90` counts a mid-turn win; `:101-113` tests it directly. |
| TEST-003 | RESOLVED | §2.2.5 now states identifier order; `match_records.rs:125` matches it. |
| TEST-004 | RESOLVED | §2.3.2 now requires a suitable ship; the naval tests follow that text. See TEST-036. |
| TEST-005 | RESOLVED | `ai_full_game.rs:101-115` requires 10 war rounds and 10 contact rounds for Germany. |
| TEST-006 | PARTIAL | Scores, digest, peace, sea war and summed counters are covered. Per-power attribution remains (TEST-037). |
| TEST-007 | HONORED | `batch.rs:110-113` asserts `EngineFault`; the file header records the unreachable codes. |
| TEST-008 | PARTIAL | Ratio, sight, cut-off unit and combat-value rows are exact. Route length remains (TEST-038). |
| TEST-009 | RESOLVED | `garrison_orders.rs:80-128` covers all five cases. The port and airfield repeat was declined (honored). |
| TEST-010 | RESOLVED | `advance_orders.rs:83-102` covers nearer versus richer, and water reversing the choice. |
| TEST-011 | RESOLVED | `ground_orders.rs:80-101,162,264-268,279-292`. |
| TEST-012 | RESOLVED | `air_orders.rs:234-267`. |
| TEST-013 | RESOLVED | `naval_orders.rs:189-250,294-297,406-415` covers all six cases. |
| TEST-014 | RESOLVED | `strategic_candidates.rs:69-80` asserts sorted rule numbers and all six rules. |
| TEST-015 | RESOLVED | `strategic_refit.rs:69-81` has the control and an outdated ship. |
| TEST-016 | RESOLVED | `standing_order_summary.rs:195-230`. |
| TEST-017 | RESOLVED | `ai_first_rounds.rs:139-167` compares theatres and checks every cap. |
| TEST-018 | RESOLVED | Items 1 to 4 and 7 are repaired; the mismatch line is honored as untestable. See TEST-039. |
| TEST-019 | PARTIAL | The cases were added (`turn_player.rs:162-186`, `turn_player_faults.rs:188-219`), but the live `ActiveFowView` case is defective (TEST-034). Victory during a theatre's orders is honored as unreachable. |
| TEST-020 | RESOLVED | The shared helpers are now in `common/planning.rs` and `common/scenario.rs`. |
| TEST-021 | RESOLVED | `watched_engine.rs:284-286` ties each applied action to the last validated one. See unverified point 1. |
| TEST-022 | RESOLVED | `strategic_industry.rs:99-108`, `turn_player.rs:316`, `directives.rs:229-242`. |
| TEST-023 | RESOLVED | `tool_arguments.rs:72-76` rejects an echo of the whole list. |
| TEST-024 | RESOLVED | `turn_player.rs:222-243` asserts the key set without `steps`. |
| TEST-025 | RESOLVED | `strategic_refit.rs:18-19` now says `(9, 0)`. |
| TEST-026 | RESOLVED | `common/tool.rs:136-139` asserts there are no deposits. |
| TEST-027 | RESOLVED | `common/tool.rs:41-43` and `tool_arguments.rs:105-107` remove old output. |
| TEST-028 | RESOLVED | `batch.rs` and `air_orders.rs` tests are split and named by outcome. |
| TEST-029 | RESOLVED | `only_assembly` and `injected_refusal` replace the repeats. |
| TEST-030 | RESOLVED | `tool_seed_list.rs` is now `tool_arguments.rs` and holds the archive test. |
| TEST-031 | RESOLVED | The catalogue moved to `common/catalog.rs`. |
| TEST-032 | OPEN | Build plan item 4 still names no way for Node to reach Rust. |
| TEST-033 | PARTIAL | Item 2a takes both readings but does not order the second before tuning or say where figures are kept. |

## Unverified Points (Not Counted)

These depend on crates the auditors did not fully read. A `fixture:` failure in the Red run, or the first Green run, should settle points 2 to 6.

1. `turn_player.rs:150-157` requires that every applied action, including the executor's, was the last one validated. §2.2.4 binds only candidates and garrison actions. TEST-021 asked for a check of `tactical_executor` first, and no record of that check was supplied. If the executor validates an alternative in between, limit the assertion to candidates and garrison actions.
2. `strategic_candidates.rs:69-80` needs a refit to fit in the 40% share after six reinforcements, research and a conversion.
3. `posture_boundaries.rs:101-104` needs the view to show the exact strength of a spotted enemy.
4. `advance_orders.rs:87,93` creates a sea zone without hexes, which the scenario validator may refuse.
5. `match_records.rs:127` expects both powers to be at war for `final_turn` rounds, which could fail if Britain won in mid-turn.
6. `match_records.rs:339-353` calls `end_turn` without checking for a victor.
