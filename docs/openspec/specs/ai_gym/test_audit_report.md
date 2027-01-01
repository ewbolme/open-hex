---
sdd_report_id: TAR-ai_gym
sdd_subsystem_id: ai_gym
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/ai_gym/tests/tool_tournament.rs]
---

# Test Audit Report: `ai_gym` (Iteration 3)

## Audit Summary

- **Verdict**: `APPROVED`. There are no Blockers, 1 Major and 5 Nits. Approval means that no Blocker is open; the Major and the Nits are still open.
- **Iteration 2 closure**: of 11 findings, 10 are `RESOLVED` and 1 is `HONORED` (TEST-049, deferred). The part of TEST-045 that was not requested is honoured too.
- **Origin**: the Major (TEST-053) is labelled `[EARLIER-ROUND MISS]` by its auditor. No Nit carries that label; TEST-055 is in an unchanged file and follows the design amendment. There are no pre-existing findings, since every file is new in this cut.
- **Scope**: 12 modified test and helper files were audited against `docs/openspec/specs/ai_gym/design.md`, with its amended lines in §2.2.5 and §2.6. The other 37 files are unchanged; some were read for the amended requirements (INV-5, G-6). Production files are still stubs.
- **Reviewers**: `test-rigor`, `test-fidelity`, `test-maintainability` and `practical-verification` (short names for `sdd-egm-code-auditor-*`). All four completed and reported `compacted: false`. The two heavy reviewers were requested as `opus` at `medium` effort, and no rejection or substitution was reported.
- **Passes**: `test-maintainability` and `practical-verification` reported no findings.
- **Zero-Test Guardrail**: passed. The design declares `unit`-tier deliverables and test files are present.
- **Spec conflicts**: none to escalate.
- **Verification limits**: the reviewers read the code and ran nothing. The synthesizer did not run the tests or re-check line references. The expected figures in TEST-053 come from the reviewer and were not re-derived.

### Notes for Remediation

- All six findings are test-only edits.
- TEST-049 stays deferred to the implementation. The build plan does not mention it, so the implementation step has to carry it.

### Tier Notes

- 🟢 FAST_PASS: No eval files to audit (`sdd-egm-code-auditor-eval-rigor` pruned; the design declares no `eval`-tier deliverable).
- 🟢 FAST_PASS (Carryover): the 37 unchanged test and helper files are carried forward from iteration 2.

## Summary Index

Locations are relative to `crates/ai_gym/tests/`.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-053 | 🟡 Major | test-rigor | `tool_tournament.rs:183-214`, `tool_score.rs:123-133` | `[EARLIER-ROUND MISS]` Self-play figures in text and Markdown are unchecked |
| TEST-054 | 🟢 Nit | test-rigor | `common/tool.rs:131-164` | Game-line checks pass with sides or totals swapped |
| TEST-055 | 🟢 Nit | test-rigor | `seat_builder.rs:208-223` | Identity file key `paths_not_applied` is never read |
| TEST-056 | 🟢 Nit | test-rigor | `tool_tournament.rs:67-91` | Header entry details are unchecked in text and Markdown |
| TEST-057 | 🟢 Nit | test-fidelity | `tool_arguments.rs:117-121` | Zero-worker clue rejects a message that says `worker` |
| TEST-058 | 🟢 Nit | test-fidelity | `tool_tournament.rs:132-152` | Line filter can drop a valid incomplete-game line |

## Majors

### [🟡 Major] TEST-053: `[EARLIER-ROUND MISS]` The self-play figures in text and Markdown output are unchecked
* **Location**: `crates/ai_gym/tests/tool_tournament.rs:183-214` (`self_play_tells_milestones_and_failed_checks`); `crates/ai_gym/tests/tool_score.rs:123-133` (`text_and_markdown_tell_milestones_and_failed_checks`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
              "B-2",
              "Germany capitulates at once",
              "rear_idle_units",
              "33",
          ],
  ```
* **Coverage Gap**:
  1. Design §2.2.5 says that each entry's self-play tells the games in which each milestone was met, how many checks applied, passed and did not apply, each failed check with power, value and limit, and each incomplete game.
  2. The test checks only the milestone ids and texts, the check's name and the substring `33`. An output with no "met in" count, with missing or swapped check counts, or with a failed check that names no power or limit passes.
  3. `33` is searched in the whole output, so a printed bundle hash can satisfy it.
  4. `tournament_results.rs` checks these figures in the library table only. `score` has the same gap for the power and limit of a failed check.
  5. No test asserts the incomplete self-play game, although `run_with_an_incomplete_game` already produces one.
* **Recommended Tests**:
  1. Run the self-play test on two seeds, `1938..1939`, and use `assert_line_with_words` on values that the library tests establish.
  2. In `tool_score.rs`, require the same failed-check line.
  3. For the incomplete self-play game, run the quitting seat as the only entry and require its seed.

  | Input | Expected Result |
  | :--- | :--- |
  | Milestone `B-1` over two seeds | One line holds `B`, `1` and `2` games met |
  | Milestone `B-2` over two seeds | One line holds `B`, `2` and `0` games met |
  | Check counts | One line holds `8`, `4` and `20` |
  | Failed check, for `uk` and for `germany` | One line holds the power, the words of `rear_idle_units`, `33` and `0` |
  | Only entry quits on one seed | The incomplete game is named with its seed |

  Synthesizer note: the reviewer also suggested requiring the seed on the failed-check line and the word `incomplete`. The §2.2.5 table names neither (both appear only in its sample output), so they are left out here to avoid a repeat of TEST-046.

## Minor / Nit Findings

Paths are relative to `crates/ai_gym/tests/`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-054 | `common/tool.rs:131-164` (`assert_line_with_words`, `words_about_game`) | Words are checked for presence, not order, so swapped sides or totals pass. | Check that the Allied name and total come first, or say in the doc comment that order is free. |
| TEST-055 | `seat_builder.rs:208-223` | `paths_not_applied` is checked on the returned value only, never in the identity file. | Compare the file's list with `seat.paths_not_applied`, then rebuild and require `reused` with the same list. |
| TEST-056 | `tool_tournament.rs:67-91` | `red` and `blue` also stand in game lines, so a header without entries passes. | Require a header line per entry with name, `self`, AI version and `unknown`. |
| TEST-057 | `tool_arguments.rs:117-121` | "at least one worker is needed" is a valid message but lacks `workers`. This refines the fix asked for in TEST-048. | Use the clue `worker`. |
| TEST-058 | `tool_tournament.rs:132-152` (`is_line_of_a_game`) | An incomplete-game line that repeats "may not recur" is filtered out, so a valid output fails. | Drop the filter; require three lines with `idler`, `quitter` and `1938` besides the complete game's line. |

## Prior-Finding Closure

Paths are relative to `crates/ai_gym/tests/`. The full text of the iteration 2 findings is in the iteration 2 version of this file (commit `67e703b`).

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-042 (Blocker: identity-file key names) | RESOLVED | Design §2.6 step 5 now names the keys used at `seat_builder.rs:138-143` |
| TEST-043 (Blocker: reason across repositories) | RESOLVED | All three runs share one repository and one bench |
| TEST-044 (Major: starting total of `score_peaks`) | RESOLVED | `history_conditions.rs:30`: start 80, round 1 total 90 |
| TEST-045 (Major: pairing figures) | RESOLVED | Margin, seeds won, incomplete game, game lines and milestone texts asserted; unrequested part HONORED |
| TEST-046 (Major: invalid-pairing words) | RESOLVED | Design §2.2.5 now quotes `proves nothing`; the test asserts it both ways |
| TEST-047 (Nit: seed margin extremes) | RESOLVED | `tournament_results.rs:133-144` |
| TEST-048 (Nit: zero-worker clue) | RESOLVED | `tool_arguments.rs:117-121`; see TEST-057 |
| TEST-049 (Nit: git location variables) | HONORED (DEFERRED) | Left to the implementation; no test change |
| TEST-050 (Nit: seat helper names) | RESOLVED | Both helpers renamed; no old name left |
| TEST-051 (Nit: repeated builder) | RESOLVED | Three files use the shared builder; one literal stays in unchanged `milestone_files.rs:47`, with no finding |
| TEST-052 (Nit: inline shell greeting) | RESOLVED | All four tests use `greeting_commands` |

## Earlier Iterations

- All 41 findings of iteration 1 were closed or honoured. The two then `PARTIAL` (TEST-007, TEST-017) were followed by TEST-044 and TEST-045, now resolved.
- TEST-014 and TEST-016 were honoured with their rejected parts not raised again.
- The open questions of iteration 1 were settled in iteration 2 with no finding (commit `67e703b`).
