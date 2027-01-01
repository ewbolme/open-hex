---
sdd_report_id: TAR-standard_ai
sdd_subsystem_id: standard_ai
review_dispatch: "batch; peak 4/4; eligible 4; none (results delivered grouped)"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/europe_atlantic_harness/tests/ai_hash_parity.rs
---

# Test Audit Report: `standard_ai`, iteration 4 (delta audit after a design amendment)

## Audit Summary

**Verdict: APPROVED.** 0 Blocker, 1 Major, 2 Nit.

* **Open Major:** TEST-045. The closing-line test would pass a tool that credits the victories to the wrong side. The fix is one added assertion. The verdict does not depend on it.
* **Prior findings:** TEST-043 and TEST-044 are resolved. No earlier finding was reopened.
* **Where the active findings are:** TEST-045 is tagged `[EARLIER-ROUND MISS]`: its test did not change, and the amended §2.2.6 bears on it. TEST-046 and TEST-047 are in code that is new or changed in this round. No Major is in changed code.
* **Audit integrity:** compacted agents: none. Unknown compaction status: none. `ai_hash_parity.rs` was cleanly audited in full mode this round. The other two changed files were audited in delta mode.
* **Basis:** static reading only. Nothing was compiled or run.

Tier notes:

* `sdd-egm-code-auditor-test-rigor`: 1 Major, 1 Nit.
* `sdd-egm-code-auditor-test-fidelity`: 1 Nit.
* `sdd-egm-code-auditor-test-maintainability`: 🟢 PASS, no findings.
* `sdd-egm-code-auditor-practical-verification`: 🟢 PASS, no findings. Run again because the design was amended.
* `sdd-egm-code-auditor-eval-rigor`: 🟢 FAST_PASS: No eval files to audit.
* 🟢 FAST_PASS (Carryover): the other 35 test files are unchanged and are carried forward.

## Design Amendment Coverage

| Design place | Test change | Result |
|---|---|---|
| §1.3, goal G-4 | The Poland test and its constant are removed from `ai_full_game.rs`. | Matches. The two remaining G-4 clauses are still asserted per power and recorded seed. |
| §2.2.6 | `tool_output.rs` checks the side name in front of each figure. | Covers game lines and digest lines. The closing line is open (TEST-045). |
| §2.2.7 | `ai_hash_parity.rs` asserts the recorded AI version. | Matches. |

The auditors report that the new version check and the new label checks fail against the current production code, as intended in the Red phase.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
|---|---|---|---|---|
| TEST-045 | 🟡 Major | test-rigor | `tool_output.rs:112-117,167-183` | [EARLIER-ROUND MISS] Closing line's victory counts not checked by side |
| TEST-046 | 🟢 Nit | test-rigor | `tool_output.rs:235-240` | Digest check passes when scores and attack counts are swapped |
| TEST-047 | 🟢 Nit | test-fidelity | `tool_output.rs:95-110` | Label check accepts only the example lines' exact token spelling |

## Major: coverage gap

### [🟡 Major] TEST-045: [EARLIER-ROUND MISS] The closing line may credit victories to the wrong side
* **Location**: `crates/standard_ai/tests/tool_output.rs:112-117,167-183` (`assert_closing_counts`, `the_closing_line_counts_the_victories`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor` (`sdd-egm-code-auditor-practical-verification` noted the same gap outside its lens)
* **Verbatim Evidence**:
  ```rust
  let mut counts = vec![5, allied_victories, 5 - allied_victories];
  counts.retain(|count| *count > 0);

  let closing_line = closing_line_of_five_games(&pack, &[]);

  assert_closing_counts(&closing_line, &counts);
  ```
* **Coverage Gap**:
  1. The test compares the numbers as an unordered set. If `closing_line` in `cli/text_report.rs` swapped the allied and the axis victories, the line would hold the same numbers and the test would pass.
  2. §2.2.6 requires victories per side, and the amended text says that every pair of figures in a `text` line is labelled with its side. This round added side checks to the game lines and the digest lines only.
* **Recommended Tests**:
  1. Add one assertion to the existing test, with no new fixture. Split the closing line at its commas. The part that contains `allie` must show `allied_victories`, and the part that contains `axis` must show `5 - allied_victories`.
  2. Accept a missing part when its count is zero. Five games cannot split evenly, so a swap always fails. `allie` matches both "allies" and "allied", so the wording stays free.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
|---|---|---|---|
| TEST-046 | `crates/standard_ai/tests/tool_output.rs:235-240` (`assert_shows_digest`) | The helper sorts each side's two figures. A digest line with attack counts behind "VP" and scores behind "ground attacks" would pass. `SPEC_AMBIGUITY`: §2.2.6 requires the side label and gives the wording only as an example. | Optional. If the order in the example is binding, compare in line order (drop the two `sort()` calls). Otherwise leave it. |
| TEST-047 | `crates/standard_ai/tests/tool_output.rs:95-110` (`assert_labels_figures`) | The helper needs `allies ` or `axis ` directly before the digits. `VP allies: 640` labels the figure but would fail. `SPEC_AMBIGUITY`: §2.2.6 gives the line format only as an example. | No test change. Leave it, or add one clause to §2.2.6: the side name stands directly before its figure, separated by one space. |

## Prior-Finding Closure

| Prior ID | Status | Evidence |
|---|---|---|
| TEST-043 | RESOLVED | `strategic_production.rs:119-138` (`capacity_for_a_part_of_an_item_adds_no_item`): 130 capacity gives 3 items, and rounding up would give 4. The non-zero remainder is asserted. |
| TEST-044 | RESOLVED | `count_actions` is defined once at `common/planning.rs:133-140` and used in `match_report_totals.rs:55-57` and `match_records.rs:68,72,117,121`. |
| TEST-007 | HONORED (REJECTED/DEFERRED) | No seam for the unreachable codes, as decided. Not raised again. |

The other findings from TEST-001 to TEST-042 were closed or honored in iterations 2 and 3 and were not reopened. The amendment does not affect the Germany premise of TEST-005.

## Notes (Not Counted)

1. For G-8, §4.3.3 asks for the wall time of the eight-seed batch with 1 and with 4 workers, and for equal output. `--timings` reports per-game times only, so time the whole command.
2. Carried from iteration 3, not re-examined: `match_report_totals.rs` expects an entry for Germany on the hand-played side, and needs the British units to attack at least once within two rounds. Either failure would show as a loud test failure in the Red or first Green run, not as a false pass.
