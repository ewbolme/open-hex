---
sdd_report_id: TAR-standard_ai
sdd_subsystem_id: standard_ai
review_dispatch: "batch; peak 4/4; eligible 4; none (results delivered grouped)"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/standard_ai/tests/match_report_totals.rs
---

# Test Audit Report: `standard_ai`, iteration 3 (Red phase, re-audit after repairs)

## Audit Summary

**Verdict: APPROVED.** 0 Blocker, 1 Major, 1 Nit.

* **Open Major:** TEST-043. The tests would pass a planner that breaks the amended queue-length rule. The fix is one added case. The verdict does not depend on it.
* **Prior findings:** TEST-032 to TEST-042 are all resolved. The three partial findings of iteration 1 (TEST-006, TEST-008, TEST-019) are closed with them.
* **Where the active findings are:** TEST-044 is in code that is new or changed in this round. TEST-043 is in two test files that did not change. It is in scope because the design rule they cover was amended. None is tagged `[EARLIER-ROUND MISS]`.
* **Audit integrity:** compacted agents: none. Unknown compaction status: none. One file was cleanly audited in full mode this round (listed in the front matter). The other nine changed files were audited in delta mode.
* **Basis:** static reading only. Nothing was compiled or run. The production files are failing stubs, so "passes" means that a finished implementation would pass.

Tier notes:

* `sdd-egm-code-auditor-eval-rigor`: 🟢 FAST_PASS: No eval files to audit.
* `sdd-egm-code-auditor-test-fidelity`: 🟢 PASS, no findings.
* `sdd-egm-code-auditor-practical-verification`: 🟢 PASS, no findings. Run again because the design was amended.
* 🟢 FAST_PASS (Carryover): the other 28 test files are unchanged and are carried forward. The one iteration 2 finding in them (TEST-035, `wartime_economy.rs`) was checked again.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
|---|---|---|---|---|
| TEST-043 | 🟡 Major | test-rigor | `wartime_economy.rs:61-81`, `strategic_production.rs:113-117` | Amended queue rule tested only where both roundings agree |
| TEST-044 | 🟢 Nit | test-maintainability | `match_report_totals.rs:41-47` | Step-log counting loop is written in two files |

## Major: coverage gap

### [🟡 Major] TEST-043: The amended queue-length rule is tested only where rounding down and rounding up agree
* **Location**: `crates/standard_ai/tests/wartime_economy.rs:61-81` (`the_wartime_queue_is_sized_from_the_capacity_that_is_left`); `crates/standard_ai/tests/strategic_production.rs:25,113-117` (`FULL_QUEUE`, `an_empty_queue_is_filled_to_one_turn_of_work_plus_one`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let remaining = available_capacity(&engine);
  assert!(items_for(remaining) < items_for(whole_capacity));
  assert_eq!(
      proposed_items(&candidates).len(),
      items_for(remaining),
  ```
* **Coverage Gap**:
  1. §2.3.1 rule 3 now counts "only items that can get the engine's full per-item spending for a turn", plus one item. A planner that also counts a partly funded item (rounding up) breaks this rule and passes every test.
  2. In the wartime fixture the per-item maximum is 50 and 50 factories give 500 capacity. By the auditor's calculation the other rules take 200: six reinforcements 90, research 50, one conversion 20 and two wing refits 40. That leaves 300, a multiple of 50, so both readings give 7 items.
  3. The exact-length tests in `strategic_production.rs` use 100 capacity, also a multiple of 50. The 5,000-capacity tests stop at a cap.
  4. The figure of 200 assumes that the planner proposes the full set of candidates, which was not run. Either way, no premise asserts that the remainder is not a multiple of 50.
* **Recommended Tests**:
  1. Add one case to `strategic_production.rs`, where nothing but production spends capacity: `producing_britain()` with `set_british_factories(&mut bundle, 13)`, which gives 130 capacity.
  2. Assert as a premise that `130 % MAX_PRODUCTION_IC_PER_ITEM_PER_TURN != 0`.
  3. Expect `130 / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN + 1` items.

     | Input | Expected Result |
     |---|---|
     | 13 factories (130 capacity), empty queue | 3 items; a planner that rounds up proposes 4 |

  4. The wartime test can stay as it is. It still proves that the queue is sized from the remaining capacity.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
|---|---|---|---|
| TEST-044 | `crates/standard_ai/tests/match_report_totals.rs:41-47` (`count_steps`); `crates/standard_ai/tests/match_records.rs:39-55` (`kept_actions`, `count_actions`) | The same filter-and-count over a step log is written twice (`AGENTS.md`: do not repeat a block of logic). Borderline. | Put one documented `count_actions(steps, is_counted)` in `common/planning.rs`, call it from both files and remove `kept_actions`. |

## Prior-Finding Closure

| Prior ID | Status | Evidence |
|---|---|---|
| TEST-006, TEST-008, TEST-019 | RESOLVED | Partial in iteration 2; closed through TEST-037, TEST-038 and TEST-034. |
| TEST-007 | HONORED (REJECTED/DEFERRED) | No seam for the unreachable codes, as decided. Not raised again. |
| TEST-032 | RESOLVED | Build plan item 4 names the throwaway `wasm32` shim through which Node reaches Rust. |
| TEST-033 | RESOLVED | Item 2a places the full-heuristics cost reading before tuning and says where the figures are kept. |
| TEST-034 | RESOLVED | `turn_player_faults.rs:187-202` enters in `LiveExecution`, as does the related row at `:218`; `engine_in_stage` is shared. |
| TEST-035 | RESOLVED | Design amended. `wartime_economy.rs:71-80` states the new rule exactly. See TEST-043 on what the fixture can detect. |
| TEST-036 | RESOLVED | `naval_orders.rs:433-442,446-466` cover the transport-only fleet and the mixed fleet. |
| TEST-037 | RESOLVED | `match_report_totals.rs:132-150` asserts that Britain leads in all three counts, then compares per power. |
| TEST-038 | RESOLVED | `posture_boundaries.rs:52-63,122`: straight distance 5, land route 9, both asserted. |
| TEST-039 | RESOLVED | `tool_output.rs:164-174` requires the two closing lines to differ. Their wording stays unpinned. |
| TEST-040 | RESOLVED | `naval_orders.rs:392-415` tests exactly 24 and 25 hexes, at sea and in port. |
| TEST-041 | RESOLVED | `tool_output.rs:89-93` adds `assert_shows_numbers`, used at `:131` and `:202`. |
| TEST-042 | RESOLVED | `directives.rs:201-210` has one helper, used at `:217` and `:241`. |

The other findings from TEST-001 to TEST-031 were closed or honored in iteration 2 and were not reopened.

## Unverified Points (Not Counted)

A failure in the Red run or the first Green run should settle these.

1. `match_report_totals.rs:121-127,135` expects an entry for Germany on the hand-played side. If Germany never played a turn, the test would fail loudly. That is a fixture failure, not a false pass.
2. `match_report_totals.rs:132-147` needs the British units to attack at least once within two rounds under the executor's own rules. Otherwise the premise assertion fails.
3. The unverified points of the iteration 2 report were not reported on again. They are in the committed iteration 2 report.
