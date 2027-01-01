---
sdd_report_id: TAR-ai_gym
sdd_subsystem_id: ai_gym
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/ai_gym/tests/common/games.rs, crates/ai_gym/tests/common/git.rs, crates/ai_gym/tests/common/milestones.rs, crates/ai_gym/tests/common/records.rs, crates/ai_gym/tests/common/scratch.rs, crates/ai_gym/tests/common/seat_programs.rs, crates/ai_gym/tests/common/tool.rs, crates/ai_gym/tests/common/tournaments.rs, crates/ai_gym/tests/entry_names.rs, crates/ai_gym/tests/forfeit_records.rs, crates/ai_gym/tests/game_end.rs, crates/ai_gym/tests/history_conditions.rs, crates/ai_gym/tests/history_outcomes.rs, crates/ai_gym/tests/history_score.rs, crates/ai_gym/tests/in_process_seat.rs, crates/ai_gym/tests/milestone_draft.rs, crates/ai_gym/tests/process_seat_faults.rs, crates/ai_gym/tests/record_air_support.rs, crates/ai_gym/tests/record_position.rs, crates/ai_gym/tests/record_turns.rs, crates/ai_gym/tests/seat_equality.rs, crates/ai_gym/tests/seat_faults.rs, crates/ai_gym/tests/seat_protocol.rs, crates/ai_gym/tests/tool_arguments.rs, crates/ai_gym/tests/tool_play.rs, crates/ai_gym/tests/tool_score.rs, crates/ai_gym/tests/tool_tournament.rs, crates/ai_gym/tests/tournament_baseline.rs, crates/ai_gym/tests/tournament_records.rs, crates/ai_gym/tests/tournament_results.rs]
---

# Test Audit Report: `ai_gym` (Iteration 2)

## Audit Summary

- **Verdict**: `CHANGES_REQUESTED`. There are 2 Blockers, 3 Majors and 6 Nits.
- **Blockers**: both are test-side fixes. In each, a test rejects an implementation that the design allows. Both were introduced by the repair round.
- **Origin**: 10 findings concern code the repair changed or helpers it calls. 1 (TEST-045) is an `[EARLIER-ROUND MISS]`. There are no pre-existing findings, since every file is new in this cut.
- **Iteration 1 closure**: of 41 findings, 37 are `RESOLVED`, 2 are `HONORED` (TEST-014, TEST-016) and 2 are `PARTIAL` (TEST-007, TEST-017).
- **Scope**: 45 changed test and helper files (7 new, 38 modified) were audited against `docs/openspec/specs/ai_gym/design.md`, with its amended §2.2.1. Production files are still stubs.
- **Reviewers**: `test-rigor`, `test-fidelity`, `test-maintainability` and `practical-verification` (short names for `sdd-egm-code-auditor-*`). All four completed and reported `compacted: false`. The two heavy reviewers were requested as `opus` at `medium` effort, and no rejection or substitution was reported.
- **Zero-Test Guardrail**: passed. The design declares `unit`-tier deliverables and test files are present.
- **Spec conflicts**: none to escalate. No Blocker opposes another and no Blocker is tagged `SPEC_AMBIGUITY`. TEST-046 is a Major tagged `SPEC_AMBIGUITY`.
- **Severity differences**: TEST-043 was rated Blocker by `test-fidelity` and Nit by `practical-verification`. TEST-046 was rated Major and Nit by the same two. The higher rating is kept.
- **Verification limits**: the reviewers read the code and ran nothing. The synthesizer did not run the tests or re-check line references. No reviewer compared the milestone conditions in `milestone_draft.rs` with the Standard AI's design (TEST-010).

### Notes for Remediation

- TEST-042 and TEST-043 are small test-only edits.
- TEST-046 is best fixed by one line in design §2.2.5. The test then stays as it is.
- TEST-049 belongs to production code in the Green phase and needs no test change.

### Tier Notes

- 🟢 FAST_PASS: No eval files to audit (`sdd-egm-code-auditor-eval-rigor` pruned; the design declares no `eval`-tier deliverable).
- 🟢 FAST_PASS (Carryover): Unchanged files `common/pack.rs`, `common/scripted_seat.rs`, `competence_measures.rs` and `restricted_engine.rs` carried forward from iteration 1.

## Summary Index

Locations are relative to `crates/ai_gym/tests/`.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-042 | 🔴 Blocker | test-fidelity | `seat_builder.rs:135-147` | Identity-file test requires JSON key names the design never gives |
| TEST-043 | 🔴 Blocker | test-fidelity, practical-verification | `tool_tournament.rs:185-226` | Exclusion reason is compared across different scratch repositories |
| TEST-044 | 🟡 Major | test-rigor | `history_conditions.rs:23-33, 219-227` | `score_peaks` cannot tell starting total from round 1 total |
| TEST-045 | 🟡 Major | test-rigor | `tool_tournament.rs:66-89`, `tool_score.rs:86-104` | `[EARLIER-ROUND MISS]` Pairing figures in text and Markdown are unchecked |
| TEST-046 | 🟡 Major | test-fidelity, practical-verification | `tool_tournament.rs:146-166` | Invalid-pairing warning is pinned to a phrase never quoted |
| TEST-047 | 🟢 Nit | test-rigor | `tournament_results.rs:98-99, 122-123` | Swapped seed margin minimum and maximum can pass |
| TEST-048 | 🟢 Nit | test-rigor | `tool_arguments.rs:97, 111` | Zero-worker refusal clue matches almost any message |
| TEST-049 | 🟢 Nit | test-fidelity | `baseline.rs:89-94` and two more | In-process builder calls inherit git location variables |
| TEST-050 | 🟢 Nit | test-maintainability | `common/seat_programs.rs:92-110` | Two seat helper names suggest something is absent |
| TEST-051 | 🟢 Nit | test-maintainability | `milestone_draft.rs:49-51` and two more | `NeverCapitulates` builder is still repeated in three files |
| TEST-052 | 🟢 Nit | test-maintainability | `process_seat_faults.rs:355-360` and three more | Shell greeting is rebuilt inline in four tests |

## Blockers

### [🔴 Blocker] TEST-042: The identity-file test requires JSON key names that the design does not give
* **Location**: `crates/ai_gym/tests/seat_builder.rs:135-147` (`seat_of_other_commits_is_built_again`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  for field in ["baseline_commit", "entry_commit"] {
      let seat = workshop.build("HEAD~1");
      let text = fs::read_to_string(&seat.identity_file).expect("the file exists");
      let mut identity: Value = serde_json::from_str(&text).expect("the file is JSON");
      assert!(identity[field].is_string(), "{text}");
  ```
* **What's Wrong**:
  1. Design §2.6 step 5 says what the identity file holds (the baseline commit, the entry commit and the files not applied), but names no JSON keys.
  2. A builder that writes `{"baseline": ..., "entry": ...}` and compares both commits meets the design. It still fails at `is_string()`, before any reuse is tested.
  3. The check came in with the repair of TEST-019.
* **How to Fix**:
  1. Keep the behavior and drop the key names. For each of `seat.baseline_commit` and `seat.entry_commit`, assert that the file text holds the commit, then write `text.replace(commit, &"1".repeat(40))`.
  2. Remove the `serde_json::Value` import if nothing else uses it.
  3. The other way is to name the keys in design §2.6.

  | Input | Expected Result |
  | :--- | :--- |
  | Only the baseline commit text replaced | `reused == false` |
  | Only the entry commit text replaced | `reused == false` |

### [🔴 Blocker] TEST-043: The exclusion reason is compared across three different scratch repositories
* **Location**: `crates/ai_gym/tests/tool_tournament.rs:185-226` (`run_with_unknown_revision`, `excluded_entry_is_told_with_its_reason`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```rust
  let table: TournamentTable = parse_output(&run_with_unknown_revision("json"));
  let excluded = &table.excluded[0];
  for format in ["text", "markdown"] {
      let run = run_with_unknown_revision(format);
      assert_tells(&run.output, &[&excluded.entry, &excluded.reason]);
  ```
* **What's Wrong**:
  1. Each call of `run_with_unknown_revision` makes a new `ScratchRepository` and a new `ToolBench`, at new paths.
  2. The reason from the JSON run is then searched for in runs on other directories.
  3. A correct reason that names its repository, for example "`no-such-branch` names no commit in `<scratch path>`", fails the test.
* **How to Fix**:
  1. Create one repository and one bench in the test and pass them to the helper, so that all three runs share the same paths.

## Majors

### [🟡 Major] TEST-044: `score_peaks` cannot tell the starting total from the total of round 1
* **Location**: `crates/ai_gym/tests/history_conditions.rs:23-33, 219-227` (`eventful_record`, `score_peaks_in_the_first_round_of_its_highest_total`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  set_axis_victory_points(&mut record, 5, 96);
  set_axis_victory_points(&mut record, 6, 96);
  ```
* **Coverage Gap**:
  1. Follows up TEST-007. Design §2.4 measures the peak against the side's starting total.
  2. In `quiet_record` the Axis start is 80 (`common/records.rs:45`) and every round row also holds 80 (`common/records.rs:90`).
  3. A scorer that reads `record.rounds[0].axis_victory_points` and never reads `axis_starting_victory_points` passes every `score_peaks` case here and in `history_outcomes.rs`.
* **Recommended Tests**:
  1. In `eventful_record`, add `set_axis_victory_points(&mut record, 1, 90)`. The reviewer reports that no other expectation changes.

  | Input | Expected Result |
  | :--- | :--- |
  | Axis start 80, round 1 total 90, peak 96, 120 percent | Met |

### [🟡 Major] TEST-045: `[EARLIER-ROUND MISS]` Text and Markdown output may omit or garble the pairing result
* **Location**: `crates/ai_gym/tests/tool_tournament.rs:66-89, 147-166` (`text_and_markdown_tell_the_header_and_the_pairing`, `invalid_margin_is_told_to_prove_nothing`); `crates/ai_gym/tests/tool_score.rs:86-104`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "red",
  "blue",
  "seeds won",
  "no thresholds given: checks not run",
  ```
* **Coverage Gap**:
  1. Design §2.2.5 requires the pairing margin, "seeds won a–b", each incomplete game and one line per game. No tool test compares any of these with a value.
  2. A renderer that prints no margin, the wrong sign, swapped seed counts or no tournament game lines stays green. The margin is what a reader uses to choose between versions.
  3. In `ai-gym score`, the figures of the game line and each milestone's text and met state are also unchecked.
* **Recommended Tests**:
  1. Play `write_idle_seat` against `write_idle_seat_without_axis` on one seed, and assert the values below in both text and Markdown.
  2. For game lines, reuse `assert_line_with_words` from `tool_play.rs` (moved to `common/tool.rs`) with values from the JSON run.
  3. For `score`, assert each milestone's text and met state, and the game line's seed, final round and totals, from the JSON result.
  4. Do not pin the column layout.

  | Input | Expected Result |
  | :--- | :--- |
  | Idle seat against the seat that quits as Axis, one seed | Margin `-2` is printed |
  | Same run | The "seeds won" line holds 0 and 1 in that order |
  | Same run | The incomplete game is named |

### [🟡 Major] TEST-046: The warning on an invalid pairing is pinned to a phrase the design does not quote
* **Location**: `crates/ai_gym/tests/tool_tournament.rs:146-166` (`invalid_margin_is_told_to_prove_nothing`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```rust
  let warns = run.output.contains("proves nothing");
  assert_eq!(warns, is_invalid, "{format}:\n{}", run.output);
  ```
* **What's Wrong**:
  1. `SPEC_AMBIGUITY`: design §2.2.4 says "the margin is printed but proves nothing, and the table says so". It does not fix the wording, unlike "may not recur" or "no thresholds given: checks not run".
  2. The "Each pairing" row of the §2.2.5 output table does not mention the warning.
  3. "Pairing invalid: this margin is no evidence" meets the design and fails the test.
* **How to Fix**:
  1. Keep the test, which TEST-017 needs.
  2. Quote the phrase in the design's pairing row: an invalid pairing is marked "proves nothing".
  3. Do not add alternative wordings to the test.

## Minor / Nit Findings

Paths are relative to `crates/ai_gym/tests/`.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-047 | `tournament_results.rs:98-99, 122-123` | Games with known results have equal margins on both seeds, so a min/max swap can pass. | Guard that `margins[0] != margins[1]`, or use games with a known different margin per seed. |
| TEST-048 | `tool_arguments.rs:97, 111` (`unusable_value_is_refused`) | Either clue is enough, and `0` occurs in many unrelated messages. | For the zero-worker case, accept only `workers`. |
| TEST-049 | `baseline.rs:89-94`, `seat_builder.rs:37-49`, `tournament_baseline.rs:99-111` | Library git calls inherit `GIT_DIR`, so these tests can fail inside a git hook. | In the Green phase, have the builder clear the location variables for its own git calls. |
| TEST-050 | `common/seat_programs.rs:92-110` | `write_idle_seat_without_seed` and `_without_axis` write seats that quit on that seed or side. | Rename to, for example, `write_idle_seat_that_quits_on_seed` and `write_idle_seat_that_quits_as_axis`. |
| TEST-051 | `milestone_draft.rs:49-51`, `history_conditions.rs:71`, `history_outcomes.rs:32` | The `NeverCapitulates` builder is a local closure in three files. | Add `never_capitulates(nation)` to `common/milestones.rs`. |
| TEST-052 | `process_seat_faults.rs:208-211, 341-344, 355-360, 375-380` | "Read `hello`, print the ready line" is rebuilt inline. | Add `greeting_commands(ready_line)` to `common/seat_programs.rs` and use it in `write_reacting_seat` too. |

## Prior-Finding Closure

Paths are relative to `crates/ai_gym/tests/`. The full text of the iteration 1 findings is in the iteration 1 version of this file (commit `5cfbc87`).

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 (Blocker: restricted engine in a real seat) | RESOLVED | `in_process_seat.rs:23-90` |
| TEST-002 (Blocker: last-exchange double) | RESOLVED | `seat_faults.rs:319-359` |
| TEST-003 (Major: order to an enemy unit) | RESOLVED | `seat_faults.rs:69-79` |
| TEST-004 (Major: supported-attack negatives) | RESOLVED | `record_air_support.rs:26-131`; the engine cannot stage a wing of an inactive nation |
| TEST-005 (Major: loss accounting) | RESOLVED | `record_turns.rs:70-84, 141-159` |
| TEST-006 (Major: capital and unit naming) | RESOLVED | `record_position.rs:35-56, 171-177` |
| TEST-007 (Major: starting total of `score_peaks`) | PARTIAL | `history_conditions.rs:219-225`; see TEST-044 |
| TEST-008 (Major: `side_regains` holder) | RESOLVED | `history_conditions.rs:201-215` |
| TEST-009 (Major: deadline boundary) | RESOLVED | `competence_checks.rs:201-211` |
| TEST-010 (Major: placeholder milestones) | RESOLVED | `milestone_draft.rs:78-87`; values not compared with the Standard AI's design |
| TEST-011 (Major: refusals by kind) | RESOLVED | `milestone_files.rs:207-233` |
| TEST-012 (Major: record after forfeit or victory) | RESOLVED | `forfeit_records.rs:79-118`, `game_end.rs:61-80` |
| TEST-013 (Major: trickle, flood, long line) | RESOLVED | `process_seat_faults.rs:101-103, 135-176` |
| TEST-014 (Major: `stop` and failed answers) | HONORED | `process_seat_faults.rs:352-368`, `in_process_seat.rs:94-110`; rejected part not re-raised |
| TEST-015 (Major: swapped wins) | RESOLVED | `tournament_results.rs:111-136` |
| TEST-016 (Major: mixed games, panicking worker) | HONORED | `tournament_results.rs:348-387`; rejected part not re-raised |
| TEST-017 (Major: text and Markdown omissions) | PARTIAL | `tool_tournament.rs:147-182, 219-226`; see TEST-045 (`practical-verification` rated it resolved) |
| TEST-018 (Major: masked refusals) | RESOLVED | `tool_arguments.rs:31-34, 69-78` |
| TEST-019 (Major: identity with other commits) | RESOLVED | `seat_builder.rs:135-147`; the repair raised TEST-042 |
| TEST-020 (Major: inherited `GIT_DIR`) | RESOLVED | `common/git.rs:10-63`; see TEST-049 |
| TEST-021 (Major: `play` output lines) | RESOLVED | `tool_play.rs:65-116, 230-238` |
| TEST-022 (Major: copied game helpers) | RESOLVED | `common/games.rs:67-128`, `common/milestones.rs:44-97`; see TEST-051 |
| TEST-023 (Major: copied harness code) | RESOLVED | `common/seat_programs.rs:53-72`, `common/tool.rs:96-112` |
| TEST-024 (Major: several jobs in one file) | RESOLVED | `tournament_records.rs`, `tournament_baseline.rs` |
| TEST-025 (Major: G-8 cost comparison) | RESOLVED | Build plan names the single-game comparison |
| TEST-026 (Nit: field order) | RESOLVED | `record_file.rs:97-107` |
| TEST-027 (Nit: one ship) | RESOLVED | `record_turns.rs:119-137` |
| TEST-028 (Nit: unclean baseline message) | RESOLVED | `seat_builder.rs:263-264` |
| TEST-029 (Nit: early-end notes) | RESOLVED | `history_outcomes.rs:121-139` |
| TEST-030 (Nit: game order) | RESOLVED | `tournament_games.rs:110-123` |
| TEST-031 (Nit: guard on AI strength) | RESOLVED | `tournament_games.rs:74-82` |
| TEST-032 (Nit: short time limit) | RESOLVED | `process_seat_faults.rs:23-28` |
| TEST-033 (Nit: tight shell matches) | RESOLVED | `common/seat_programs.rs:94-133` |
| TEST-034 (Nit: reused directories, unbounded reads) | RESOLVED | `common/scratch.rs:22-37`, `seat_protocol.rs:78-87` |
| TEST-035 (Nit: tests of neighbouring jobs) | RESOLVED | `entry_names.rs`, `in_process_seat.rs:112-150`, `seat_faults.rs:187-210` |
| TEST-036 (Nit: two behaviors in one test) | RESOLVED | `record_file.rs:109-139` |
| TEST-037 (Nit: repeated blocks) | RESOLVED | `seat_faults.rs:41-47`, `seat_protocol.rs:56-61`, `common/scenario.rs:504-510` |
| TEST-038 (Nit: helper name `print`) | RESOLVED | `common/seat_programs.rs:53-56` |
| TEST-039 (Nit: helper visibility) | RESOLVED | `common/tool.rs:36-45`, `common/seat_programs.rs:46`, `common/scenario.rs:295` |
| TEST-040 (Nit: live check observations) | RESOLVED | Build plan follows design §4.3.3 row by row |
| TEST-041 (Nit: gates counted as unit tests) | RESOLVED | Build plan lists them as a separate step |

## Iteration 1 Open Questions

`test-fidelity` settled each of the iteration 1 unverified points by reading the engine code. None is a finding.

- **Seed list**: `standard_ai/src/cli/seed_list.rs:50-95` returns ascending seeds and refuses duplicates and descending ranges, as the tests expect.
- **State hash and seed**: the hash includes the match seed (`sim_core/src/hash.rs:179`).
- **Advance after an attack**: the attacker moves into an emptied hex (`ground_and_supply/src/combat.rs:1061-1103`).
- **Engine-dependent fixtures**: embarking needs no port, there is no per-hex queue limit, and `unplayable_bundle` overflows as intended.
