---
sdd_report_id: TAR-ai_gym
sdd_subsystem_id: ai_gym
review_dispatch: "batch; peak 4/4; eligible 4; no shortfall (grouped delivery)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: [crates/ai_gym/tests/baseline.rs, crates/ai_gym/tests/common/catalog.rs, crates/ai_gym/tests/common/games.rs, crates/ai_gym/tests/common/milestones.rs, crates/ai_gym/tests/common/mod.rs, crates/ai_gym/tests/common/orders.rs, crates/ai_gym/tests/common/pack.rs, crates/ai_gym/tests/common/records.rs, crates/ai_gym/tests/common/scenario.rs, crates/ai_gym/tests/common/scratch.rs, crates/ai_gym/tests/common/scratch_repository.rs, crates/ai_gym/tests/common/scripted_seat.rs, crates/ai_gym/tests/common/seat_programs.rs, crates/ai_gym/tests/common/tool.rs, crates/ai_gym/tests/common/tournaments.rs, crates/ai_gym/tests/competence_checks.rs, crates/ai_gym/tests/competence_measures.rs, crates/ai_gym/tests/game_end.rs, crates/ai_gym/tests/history_conditions.rs, crates/ai_gym/tests/history_outcomes.rs, crates/ai_gym/tests/history_score.rs, crates/ai_gym/tests/milestone_draft.rs, crates/ai_gym/tests/milestone_files.rs, crates/ai_gym/tests/process_seat_faults.rs, crates/ai_gym/tests/record_events.rs, crates/ai_gym/tests/record_file.rs, crates/ai_gym/tests/record_header.rs, crates/ai_gym/tests/record_position.rs, crates/ai_gym/tests/record_turns.rs, crates/ai_gym/tests/referee_messages.rs, crates/ai_gym/tests/restricted_engine.rs, crates/ai_gym/tests/seat_builder.rs, crates/ai_gym/tests/seat_equality.rs, crates/ai_gym/tests/seat_faults.rs, crates/ai_gym/tests/seat_protocol.rs, crates/ai_gym/tests/tool_arguments.rs, crates/ai_gym/tests/tool_build.rs, crates/ai_gym/tests/tool_play.rs, crates/ai_gym/tests/tool_score.rs, crates/ai_gym/tests/tool_tournament.rs, crates/ai_gym/tests/tournament_games.rs, crates/ai_gym/tests/tournament_results.rs, crates/ai_gym/tests/tournament_run.rs]
---

# Test Audit Report: `ai_gym` (Iteration 1)

## Audit Summary

- **Verdict**: `CHANGES_REQUESTED`. There are 2 Blockers, 23 Majors and 16 Nits.
- **Scope**: 43 test and helper files, all new in this cut, audited against `docs/openspec/specs/ai_gym/design.md` before implementation (production files are stubs).
- **Reviewers**: `test-rigor`, `test-fidelity`, `test-maintainability` and `practical-verification` (short names for `sdd-egm-code-auditor-*`). All four completed and reported `compacted: false`. The two heavy reviewers were requested as `opus` at `medium` effort, and no rejection or substitution was reported.
- **Zero-Test Guardrail**: passed. The design declares `unit`-tier deliverables and test files are present.
- **Spec conflicts**: no Blocker opposes another and no Blocker is tagged `SPEC_AMBIGUITY`. Lower-severity ambiguities are noted in TEST-003, TEST-030 and "Not Verified".
- **Verification limits**: the findings are as the reviewers reported them. The synthesizer did not run the tests or re-check line references.

### Notes for Remediation

- TEST-001 and TEST-016 need production-side stub seams, so they are not test-only edits. TEST-014 builds on the TEST-001 seam.
- TEST-020 is a safety issue: under `GIT_DIR` (for example from a git hook) the fixtures can run `reset --hard` against the real repository.
- TEST-004 and TEST-005 depend on engine rules and need fixture guards.

### Tier Notes

- 🟢 FAST_PASS: No eval files to audit (`sdd-egm-code-auditor-eval-rigor` pruned; the design declares no `eval`-tier deliverable).

## Summary Index

Locations are relative to `crates/ai_gym/tests/` unless they name another document.

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | test-rigor, test-fidelity | `seat_faults.rs:338-395` | No test shows a real seat uses the restricted engine |
| TEST-002 | 🔴 Blocker | test-fidelity | `seat_faults.rs:298-327` | Last-exchange seat double fails in the first exchange instead |
| TEST-003 | 🟡 Major | test-rigor, test-fidelity | `seat_faults.rs:62-73` | Other-side action case never reaches the enemy order |
| TEST-004 | 🟡 Major | test-rigor | `record_turns.rs:134-181` | Several supported-attack conditions have no negative case |
| TEST-005 | 🟡 Major | test-rigor | `record_turns.rs:92-108` | Loss tests pass a whole-turn comparison and ignore end_turn |
| TEST-006 | 🟡 Major | test-rigor | `record_position.rs:37-146` | Capital recovery and non-march unit naming are untested |
| TEST-007 | 🟡 Major | test-rigor | `history_conditions.rs:246-256` | score_peaks passes without reading the starting total |
| TEST-008 | 🟡 Major | test-rigor | `history_conditions.rs:197-244` | side_regains never tests that the other side held it |
| TEST-009 | 🟡 Major | test-rigor | `competence_checks.rs:198-208` | Land-contact deadline is not tested at its boundary |
| TEST-010 | 🟡 Major | test-rigor | `milestone_draft.rs:30-43` | Milestone draft test accepts twelve placeholder milestones |
| TEST-011 | 🟡 Major | test-rigor | `milestone_files.rs:152-213` | Milestone file refusals cover only some condition kinds |
| TEST-012 | 🟡 Major | test-rigor | `seat_faults.rs:108-113`, `game_end.rs:28-36` | Record contents after forfeit or winning turn are unchecked |
| TEST-013 | 🟡 Major | test-rigor | `process_seat_faults.rs:84-180` | Trickled answers, flooded stderr and large lines are untested |
| TEST-014 | 🟡 Major | test-rigor | `seat_protocol.rs:127-149` | ProcessSeat stop and real seat failure answers are untested |
| TEST-015 | 🟡 Major | test-rigor | `tournament_results.rs:28-101` | Swapped or missing tournament wins go unnoticed |
| TEST-016 | 🟡 Major | test-rigor | `tournament_results.rs:134-170` | Mixed complete games and panicking workers are untested |
| TEST-017 | 🟡 Major | test-rigor, practical-verification | `tool_tournament.rs:129-169`, `tool_play.rs:155-177` | Text and Markdown may omit exclusions, invalid pairings, unwritten records |
| TEST-018 | 🟡 Major | test-rigor | `tool_arguments.rs:47-54` | Two score refusals are masked by missing files |
| TEST-019 | 🟡 Major | test-rigor | `seat_builder.rs:121-130` | Seat reuse never sees an identity file naming other commits |
| TEST-020 | 🟡 Major | test-fidelity | `common/scratch_repository.rs:118-129` | Scratch git commands inherit GIT_DIR and can hit real repository |
| TEST-021 | 🟡 Major | test-fidelity, test-rigor | `tool_play.rs:49-91` | Play output tests can read a header and skip fields |
| TEST-022 | 🟡 Major | test-maintainability | `record_position.rs:19-22` and siblings | Game, record and milestone helpers are copied across files |
| TEST-023 | 🟡 Major | test-maintainability | `tool_play.rs:193-195` and siblings | Seat fakes and harness code are copied across files |
| TEST-024 | 🟡 Major | test-maintainability | `tournament_run.rs:1-245` | tournament_run.rs holds several jobs |
| TEST-025 | 🟡 Major | practical-verification | BuildPlan, design §4.3.3 | Build plan drops the single-game cost comparison of G-8 |
| TEST-026 | 🟢 Nit | test-rigor | `record_file.rs:16-18` | Fixed field order of the record is not checked |
| TEST-027 | 🟢 Nit | test-rigor, test-maintainability | `record_turns.rs:201-219` | Ship counting uses one ship inside a two-behavior test |
| TEST-028 | 🟢 Nit | test-rigor | `seat_builder.rs:237-247` | Unclean baseline refusal is checked by code only |
| TEST-029 | 🟢 Nit | test-rigor | `history_outcomes.rs:126-136` | Early-end notes are only checked to be non-empty |
| TEST-030 | 🟢 Nit | test-rigor | `tournament_games.rs:112-126` | Game order test cannot tell name order from entry order |
| TEST-031 | 🟢 Nit | test-fidelity | `tournament_games.rs:77-80` | Tournament guard depends on how well the AI plays |
| TEST-032 | 🟢 Nit | test-fidelity | `process_seat_faults.rs:24` | Two-second limit also covers the seat greeting |
| TEST-033 | 🟢 Nit | test-fidelity | `common/seat_programs.rs:76-88` | Shell and prefix matches are tighter than the contract |
| TEST-034 | 🟢 Nit | test-fidelity | `common/scratch.rs:25`, `seat_protocol.rs:62-69` | Scratch directories can be reused; raw seat reads unbounded |
| TEST-035 | 🟢 Nit | test-maintainability | `tool_arguments.rs:140-174` and two more | Three files carry tests of a neighbouring job |
| TEST-036 | 🟢 Nit | test-maintainability | `record_file.rs:94-123` | Record file test checks two unrelated behaviors |
| TEST-037 | 🟢 Nit | test-maintainability | `seat_faults.rs:46-70` and two more | Small blocks are repeated within three files |
| TEST-038 | 🟢 Nit | test-maintainability | `process_seat_faults.rs:79-82` | Helper named print prints nothing |
| TEST-039 | 🟢 Nit | test-maintainability | `common/tool.rs:36-44` | Two helpers are more public than needed |
| TEST-040 | 🟢 Nit | practical-verification | BuildPlan | Build plan omits what live checks must observe |
| TEST-041 | 🟢 Nit | practical-verification | BuildPlan, design §4.3.1 | Build plan counts non-test gates as unit tests |

## Blockers

### [🔴 Blocker] TEST-001: No test shows that a real seat hands its AI the restricted engine
* **Location**: `crates/ai_gym/tests/seat_faults.rs:338-395` (`TestAiSeat`, `ai_that_oversteps_its_engine_forfeits`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let mut restricted = RestrictedEngine::new(&mut self.engine);
  (self.test_ai)(&mut restricted);
  let refusal = restricted.refusal().expect("the test AI was refused");
  Err(fault(refusal))
  ```
* **What's Wrong**:
  1. `TestAiSeat` wraps the engine, reads `refusal()` and builds the `SeatFault` itself, so no production seat runs.
  2. An `InProcessSeat` or `ai-gym seat` that passes the raw `TurnEngine` to the AI, or wraps it and never reads `refusal()`, passes the whole suite. `restricted_engine.rs` tests only the wrapper, and the current AI never oversteps, so `seat_equality.rs` cannot notice.
  3. Design §2.2.1 (both seat kinds hand the AI a restricted engine, and the turn is a fault however the AI's call ends), INV-4 and the §4.3.1 case of a test AI that asks for the other side's view stay unverified.
* **How to Fix**:
  1. Put the wrap, run and refusal check in one production routine that takes the AI as a function (for example a closure on `&mut RestrictedEngine` returning `Result<SeatTurn, SeatFault>`). Use it in both `InProcessSeat` and `ai-gym seat`. The stub seam must exist before the test lock.
  2. Make `TestAiSeat::play_power_turn` only call that routine, and delete the re-implementation.
  3. Cover these cases, none of which may end as `AiError`:

     | Test AI | Expected Result |
     | :--- | :--- |
     | Asks for the other side's view, returns `Ok` | `ForbiddenQuery` |
     | Asks for the other side's view, returns an error | `ForbiddenQuery` |
     | Calls `end_turn`, returns `Ok` | `ForeignStep` |
     | Calls `end_turn`, returns an error | `ForeignStep` |

### [🔴 Blocker] TEST-002: The seat double for the last exchange misfires in the first one
* **Location**: `crates/ai_gym/tests/seat_faults.rs:298-327` (`fault_in_the_exchange_after_the_last_round_forfeits`, `DivergingAtRoundEnd`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let mut allies = ScriptedSeat::new(ALLIED_ENTRY, &job, script(Vec::new()));
  ...
  Ok(if steps == [ReplayStep::EndTurn] {
      "0".repeat(64)
  ```
* **What's Wrong**:
  1. The double should give a wrong hash only when the Axis is told the end of its own turn. Britain has an empty script, so after the British turn the Axis is also told exactly `[EndTurn]`. The wrong hash therefore comes in the first exchange of round 1, before Germany plays.
  2. Both assertions, `(Axis, Diverged)` and `final_round == 1`, already hold at that point.
  3. A referee that stops at the round limit and skips the last exchange passes this test, which breaks step 8 of §2.2.2. No other test checks for a fault in that exchange.
* **How to Fix**:
  1. Give the Allied seat one step in round 1, for example `(1, UK, vec![entrench("uk_rear")])`, so only the Axis's own end of turn equals `[EndTurn]`. Alternatively, have the double count its `observe` calls and fail on the second.
  2. Assert that Germany has a row in round 1, or that `axis.0.played.len() == 1`, to prove which exchange failed.

## Majors

### [🟡 Major] TEST-003: The "action in the other side's turn" case is decided by the preceding `EndTurn`
* **Location**: `crates/ai_gym/tests/seat_faults.rs:62-73` (`fault_during_the_game_forfeits_with_its_kind`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  seat.unplayed_steps = Some(vec![ReplayStep::EndTurn, entrench(enemy_unit)]);
  ```
* **Coverage Gap**:
  1. The referee faults on the first element, `EndTurn`, with the same kind as the case above it. The second step is never looked at, so the case adds no coverage.
  2. An order to an enemy unit inside the seat's own turn is not tested at all.
  3. Possible `SPEC_AMBIGUITY`: a referee that ends turns itself seems to have no other way to reach "a step while the other side is active".
* **Recommended Tests**:
  1. Add an isolated case `[entrench(enemy_unit)]` without `EndTurn` and pin its kind (by the fault table, `RefusedStep`).
  2. If "a step while the other side is active" can only be reached through `EndTurn`, drop or rename the existing case.

### [🟡 Major] TEST-004: Several conditions for a supported attack have no negative case
* **Location**: `crates/ai_gym/tests/record_turns.rs:134-181` (`attack_is_supported_only_under_a_wing_that_can_fly`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  if is_stormy {
      hex_mut(&mut bundle, GERMAN_HEX).weather_zone_id = Some(slug(STORM_ZONE));
  }
  ```
* **Coverage Gap**:
  1. §2.3.1 joins the conditions with "and": friendly wing, close-air-support directive, sector, no storm at the target or at the wing's airfield, active nation. Only the directive's presence, the sector and the target storm are tested.
  2. Dropping the airfield-storm check, accepting any directive kind, or ignoring the nation or friendliness check all stay green.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Storm only at the wing's airfield (`LONDON`) | Attack is not supported |
  | Wing with another directive kind covering the target | Attack is not supported |
  | Wing that is not friendly covering the target | Attack is not supported |
  | Wing of an inactive nation, if the engine can express it | Attack is not supported |

### [🟡 Major] TEST-005: Loss accounting passes with a whole-turn comparison, and `end_turn` changes are not excluded
* **Location**: `crates/ai_gym/tests/record_turns.rs:92-108` (`reinforcement_does_not_hide_losses`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let steps = vec![attack, reinforce("uk_first")];
  ```
* **Coverage Gap**:
  1. The design compares strength before and after each applied action. Here the attacking unit and the reinforced unit differ, so comparing each unit only at the start and end of the turn gives the same answer.
  2. Nothing exercises "changes inside `end_turn` (supply attrition, events) are not counted", so measuring across `end_turn` also passes.
* **Recommended Tests**:
  1. Attack with a unit and then reinforce that same unit, and expect the full attack loss.
  2. Add a game in which `end_turn` lowers a ground unit's strength (a unit out of supply, for example) and expect `own_turn_ground_strength_lost == 0`.

### [🟡 Major] TEST-006: `holds_capital` recovery and the "every other action names its unit" rule are untested
* **Location**: `crates/ai_gym/tests/record_position.rs:37-55` (`capital_counts_as_lost_while_the_enemy_controls_it`), `:108-146` (`rear_idle_units_are_those_left_without_a_use`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// A power loses `holds_capital` while the other side controls its capital, and regains it.
  ...
  assert_eq!(held, [true, false, false]);
  ```
* **Coverage Gap**:
  1. The doc comment promises recovery, but the capital is never retaken, so a flag that latches to false passes.
  2. A capital held by another power of the same side (§1.4: still held) is untested, so "controller is not me" passes.
  3. Only a march counts as a naming action here. An implementation that matches only `MoveUnit` and `AttackHex` passes, although §2.3.1 says every applied action except `EntrenchUnit` names its unit.
* **Recommended Tests**:
  1. Retake London and assert `true` again.
  2. Add a capital controlled by an allied major and assert it is still held.
  3. Add rear-idle rows for a reinforced unit and for a unit that embarks in the round that is read.

### [🟡 Major] TEST-007: `score_peaks` passes without reading the starting total
* **Location**: `crates/ai_gym/tests/history_conditions.rs:246-256` (`score_peaks_in_the_first_round_of_its_highest_total`); fixture `crates/ai_gym/tests/common/records.rs:41-42`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  allies_starting_victory_points: Some(100),
  axis_starting_victory_points: Some(100),
  ```
* **Coverage Gap**:
  1. Both sides start at exactly 100, so "120 percent of the start" and "120 points" are the same number. The defective check `peak >= at_least_percent_of_start` passes every case here and in `history_outcomes.rs`.
  2. Reading the other side's starting total also passes.
* **Recommended Tests**: use unequal starts other than 100, for example Allies 150 and Axis 80.

  | Input | Expected Result |
  | :--- | :--- |
  | Axis start 80, Axis peak 96, 120 percent | Met |
  | Axis start 80, Axis peak 96, 121 percent | Not met |

### [🟡 Major] TEST-008: `side_regains` is not tested for "after the other side held it"
* **Location**: `crates/ai_gym/tests/history_conditions.rs:197-244` (`side_regains_a_hex_it_had_lost`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("never lost", side_regains(Allies, LONDON, 1, 10)),
  ```
* **Coverage Gap**:
  1. Every positive case is Allies, then Axis, then Allies, seen in control changes.
  2. Counting a hex that went Allies, Neutral, Allies as regained passes.
  3. Ignoring `start_side`, so a hex the other side held at the start is not recognized, passes.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Allies, then Neutral, then Allies | Not met |
  | `start_side` Axis, Allies take it in the window and hold it | Met |

### [🟡 Major] TEST-009: The land-contact deadline is not tested at its boundary
* **Location**: `crates/ai_gym/tests/competence_checks.rs:198-208` (`contact_that_never_follows_fails_only_past_the_deadline`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let result = british_result("land_contact", never_regain_contact, &every_limit_at(9));
  ...
  let result = british_result("land_contact", never_regain_contact, &every_limit_at(11));
  ```
* **Coverage Gap**:
  1. The first round without contact is 2 and the game ends in round 12, so exactly 10 rounds have passed.
  2. The limits 9 and 11 step over the boundary, so `<` and `<=` cannot be told apart.
* **Recommended Tests**: add limit 10. §2.3.2 exempts only a game that ended before the limit had passed, so at 10 the check applies and fails.

### [🟡 Major] TEST-010: The milestone draft test accepts twelve placeholders
* **Location**: `crates/ai_gym/tests/milestone_draft.rs:30-43` (`draft_holds_the_twelve_milestones`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(identifiers, expected);
  for milestone in milestones {
      assert!(!milestone.text.trim().is_empty(), "{}", milestone.id);
  }
  ```
* **Coverage Gap**:
  1. A file with H-1 to H-12, text "x" and the same `victor` condition everywhere passes.
  2. The stated purpose is to show that the format can express the milestones (§4.3.1), and no condition is examined.
* **Recommended Tests**: table-test each identifier against its expected `MilestoneCondition` list (kinds, nations, hexes, windows) taken from H-1 to H-12 of the Standard AI's design.

### [🟡 Major] TEST-011: Milestone file validation is tested for only some of the kinds it applies to
* **Location**: `crates/ai_gym/tests/milestone_files.rs:152-213` (`impossible_condition_is_refused_by_name`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "window that ends before it starts",
  r#"{ kind = "score_peaks", side = "axis", from_round = 5, to_round = 4, at_least_percent_of_start = 1 }"#,
  ```
* **Coverage Gap**: kinds carry their own fields, so validation can be missing per kind. These gaps pass:
  1. A reversed window in `capitulates` or `side_regains`.
  2. A hex outside the map, or one without victory points, in `side_holds`.
  3. A hex without victory points in `side_never_holds`, and a hex outside the map in `side_regains`.
  4. A file that is not valid TOML is not tested.
* **Recommended Tests**:
  1. Cross the window rule with its three kinds, and both hex rules with their three kinds.
  2. Add one TOML syntax error.

### [🟡 Major] TEST-012: The record after a mid-game forfeit, or after a winning turn that changed the map, is not asserted
* **Location**: `crates/ai_gym/tests/seat_faults.rs:108-113` (`fault_during_the_game_forfeits_with_its_kind`); `crates/ai_gym/tests/game_end.rs:28-36` (`decided_by_decision`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let record = play_sabotaged(side, sabotage, &plain_options());
  assert_eq!(forfeit(&record), (side, kind), "{case}");
  ```
* **Coverage Gap**:
  1. §2.2.2 and §2.3.1 fix when a row exists, so a `HashMismatch` leaves no row for that turn and an `UnfinishedTurn` leaves one. No test checks rows, final totals, final hash or `stop` calls for a forfeit after steps were applied.
  2. The winning decision in `game_end.rs` has `TriggerVictory` as its only effect, so skipping the capitulations and control changes of a winning turn (INV-8) stays green.
* **Recommended Tests**:
  1. Assert row presence, final values and one `stop` per seat for a `HashMismatch`, an `UnfinishedTurn` and a `Diverged` forfeit.
  2. Give the decision the effects `TransferHexes`, a morale collapse of a minor and `TriggerVictory`, and assert both events in round 1.

### [🟡 Major] TEST-013: Trickling answers, flooded standard error and large valid lines are not tested
* **Location**: `crates/ai_gym/tests/process_seat_faults.rs:84-180` (`malformed_answer_is_a_protocol_fault`, `silent_seat_forfeits_at_the_time_limit`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "a line of more than 64 MiB",
  "head -c 67108865 /dev/zero | tr '\\0' ' '\nsleep 300".to_owned(),
  ```
* **Coverage Gap**:
  1. A per-read timeout passes, although §2.5 says one deadline covers each whole exchange. Every silent seat here sends nothing, so a byte-by-byte stall could hang a game (INV-9).
  2. Standard error that is not drained passes, because no seat writes more to it than a pipe holds.
  3. A line limit that is too low (64 KiB or 1 MiB) passes, because no large valid answer is ever accepted.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Seat prints one byte per second with no newline | `Timeout` within the limit plus the margin |
  | Seat writes several hundred KiB to standard error, then answers properly | Success |
  | Valid `played` line of exactly 64 MiB, padded with spaces | Success |

### [🟡 Major] TEST-014: `ProcessSeat::stop` and the real seat's `failed` answer to `play` have no test
* **Location**: `crates/ai_gym/tests/seat_protocol.rs:127-149` (`seat_plays_a_turn`, `stopped_seat_exits_in_silence`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  seat.send(&json!({ "type": "stop" }));
  assert_eq!(seat.finish(), (String::new(), Some(0)));
  ```
* **Coverage Gap**:
  1. The test writes the `stop` line itself. A `ProcessSeat::stop` that does nothing passes everywhere, because dropping the seat kills the process.
  2. A failed turn of the gym's own seat (code, message and applied steps of the AI's error, §2.5 and §2.7) is only imitated by shell scripts. A seat that panics, or drops the code or steps, stays green.
* **Recommended Tests**:
  1. Use a script seat that notes the last request in a file, call `stop()`, and assert that `{"type":"stop"}` arrived.
  2. Through the seam of TEST-001, run a test AI that fails after one applied step, and assert code, message and steps for the in-process seat and on the wire.

### [🟡 Major] TEST-015: Swapped or missing wins in a tournament are not noticed
* **Location**: `crates/ai_gym/tests/tournament_results.rs:28-101`; `crates/ai_gym/tests/tournament_games.rs:87-126` (`exchanged`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!((pairing.wins_first, pairing.wins_second), (2, 2));
  ```
* **Coverage Gap**:
  1. `wins_first` and `wins_second` are asserted only as `(2, 2)` and `(0, 0)`, and `margins_add_up_from_the_games` does not read them.
  2. The reversal test exchanges them in both tables, so a consistent swap cancels out.
  3. The Axis wins no game with a known result, so `axis_wins` that always stays 0 passes.
* **Recommended Tests**:
  1. In `margins_add_up_from_the_games`, derive each entry's wins from the game lines and compare, with a fixture guard that the two differ.
  2. Add a scenario the Axis wins while idle, and assert `(allied_wins, axis_wins) == (0, 2)`.

### [🟡 Major] TEST-016: No result mixes complete and incomplete games, and a panicking worker is untested
* **Location**: `crates/ai_gym/tests/tournament_results.rs:134-170` (`forfeit_makes_the_pairing_invalid`, `forfeit_leaves_the_other_games_alone`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(pairing.games, 0);
  assert_eq!(pairing.pairing_margin, 0);
  ```
* **Coverage Gap**:
  1. The dead seat forfeits all of its games. An invalid pairing that still has a margin and a seed with one complete game are untested.
  2. The rule that self-play milestone and check tallies skip incomplete games is untested, because no forfeiting run has expectations.
  3. "A worker that panics gives only its game `EngineFailure`" (§2.2.4) has no test.
* **Recommended Tests**:
  1. Use a seat program that fails for one seed only (it receives `--seed`). Run it with `BORDER_MILESTONES` and assert margins, `seed_margins`, `valid: false`, tallies and `incomplete`.
  2. Provide a seam for a game that panics, and assert that the other games and the table survive.

### [🟡 Major] TEST-017: `text` and `markdown` can leave out exclusions, invalid pairings and unwritten records
* **Location**: `crates/ai_gym/tests/tool_tournament.rs:129-169` (`forfeit_gives_exit_code_one`, `excluded_entry_gives_exit_code_one`); `crates/ai_gym/tests/tool_play.rs:155-177` (`unwritten_record_gives_exit_code_one`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```rust
  assert!(!table(&json_run).pairings[0].valid);
  ```
* **Coverage Gap**:
  1. §2.2.5 requires both forms to tell excluded entries with their reason, each incomplete game and unwritten records. §2.2.4 requires the table to say that an invalid margin proves nothing. These are asserted only in JSON.
  2. A renderer without those sections passes, and the reader would trust an invalid margin.
  3. A forfeit is checked only in `text`. The manual live check of Markdown output is not a repeatable guard.
* **Recommended Tests**:
  1. For both formats, assert contract tokens only, not layout: the excluded entry (`no-such-branch`) and its `reason` string taken from the JSON table, and a marker on the invalid pairing that a valid one lacks.
  2. Add one tournament `text` run with an occupied record path, and assert that `red+blue+1938` appears on standard output.

### [🟡 Major] TEST-018: Two refusals of `score` are masked by missing files
* **Location**: `crates/ai_gym/tests/tool_arguments.rs:47-54` (`incomplete_command_line_is_refused`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "score without a record",
  &["score", "--scenario", scenario, "--milestones", "m.toml"],
  ```
* **What's Wrong**:
  1. Neither `m.toml` nor `record.json` exists. A tool that accepted zero records, or made `--milestones` optional, would still exit with 2 for the unreadable file.
  2. `assert_refused` checks only the code, a non-empty message and empty output, so the intended rule could be removed unnoticed.
* **How to Fix**:
  1. Use a real milestone file and a real saved record, so that the missing argument is the only defect.
  2. Give each case of this file a token that the message must hold (the flag or the value), since §2.2.5 says the message says what to correct.

### [🟡 Major] TEST-019: Seat reuse is not tested with an identity file that names other commits
* **Location**: `crates/ai_gym/tests/seat_builder.rs:121-130` (`seat_without_its_identity_is_built_again`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  fs::write(&seat.identity_file, "{}").expect("fixture: the file is writable");
  ```
* **Coverage Gap**: `{}` fails to parse. An implementation that reuses any seat whose identity file parses, without comparing both the baseline and entry commits (§2.6), passes.
* **Recommended Tests**: start from the valid identity file.

  | Input | Expected Result |
  | :--- | :--- |
  | Only the baseline commit replaced | `reused == false` |
  | Only the entry commit replaced | `reused == false` |

### [🟡 Major] TEST-020: Scratch repository commands inherit `GIT_DIR` and can act on the real repository
* **Location**: `crates/ai_gym/tests/common/scratch_repository.rs:118-129` (`ScratchRepository::git`); also `crates/ai_gym/tests/baseline.rs:91-95`
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let output = Command::new("git")
      .current_dir(self.path())
      .env("GIT_CONFIG_GLOBAL", "/dev/null")
      .env("GIT_CONFIG_NOSYSTEM", "1")
  ```
* **What's Wrong**:
  1. The helper neutralises the user's configuration but not `GIT_DIR`, `GIT_WORK_TREE` or `GIT_INDEX_FILE`, which take precedence over `current_dir`. Git exports such variables to hooks.
  2. If `cargo test` runs from a hook, or a shell that sets them, these fixtures run `add --all`, `commit`, `stash`, `switch`, `update-ref` and `reset --hard HEAD~1` against the developer's repository. In a normal shell the tests are isolated.
* **How to Fix**:
  1. Call `.env_remove` for `GIT_DIR`, `GIT_WORK_TREE`, `GIT_INDEX_FILE`, `GIT_COMMON_DIR` and `GIT_OBJECT_DIRECTORY` in one shared git helper, and use it in `baseline.rs` too.
  2. Remove the same variables in `run_command` of `common/tool.rs`.
  3. In-process calls to `resolve_baseline` and `build_seat` inherit them as well, so the builder should clear them for its own `git` calls.

### [🟡 Major] TEST-021: `play` output tests take the first line with the seed and skip game fields
* **Location**: `crates/ai_gym/tests/tool_play.rs:49-91` (`text_output_tells_each_game`, `markdown_output_is_a_table`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`, `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let line = run.output.lines().find(|line| line.contains(&seed));
  let line = line.expect("every game has a line");
  ...
  let row = run.output.lines().find(|line| line.contains("1938"));
  ```
* **What's Wrong**:
  1. The design asks for a line per game and does not forbid a header, and its own example has `Seeds 1939, 1940`. A similar header printed first is the line `find` returns. The text test then misses `red` and `blue`, and the Markdown test fails on `starts_with('|')`, although the output follows the design.
  2. The text test's doc comment promises the last round, but the round, outcome and milestone count of a game line are not asserted in any text output.
* **How to Fix**:
  1. Assert that some line holds all expected tokens. For Markdown, filter to lines that start with `|` first. Do not add a more elaborate parser.
  2. Use a distinctive final round and a run with milestones and assert both on the line, or correct the doc comment.

### [🟡 Major] TEST-022: Game, record and milestone helpers are copied across sibling test files
* **Location**: `crates/ai_gym/tests/record_position.rs:19-22` (`play_british_turn`) and the sites below
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  /// Plays one round on `bundle` in which Britain takes `steps`.
  fn play_british_turn(bundle: ScenarioBundle, steps: Vec<ReplayStep>) -> GameRecord {
      play_script(bundle, vec![(1, UK, steps)], &stop_after(1))
  }
  ```
* **What's Wrong** (breaks "never copy a helper"):
  1. `play_british_turn` is identical in `record_position.rs:19-22` and `record_turns.rs:41-44`.
  2. The not-started slot is `not_started` in `seat_faults.rs:213-219` and the closure `slot` in `game_end.rs:208-211`.
  3. The capitulation listing is `falls` in `record_events.rs:45-52` and is inlined in `game_end.rs:132-136`.
  4. The condition builders repeat: `capitulates` in `history_conditions.rs:47-53` and `history_score.rs:22-28` (also `belgium_falls` in `history_outcomes.rs:28-34`); `axis_peaks` in `history_conditions.rs:80-91` and `history_outcomes.rs:47-54`; the regain and hold builders in `history_conditions.rs:56-77` and `history_outcomes.rs:37-63`.
  5. `victory_hex` is in `common/records.rs:62-69` and `record_header.rs:57-64`.
  6. Building two `ScriptedSeat`s from one script repeats in `common/games.rs:63-65`, `game_end.rs:49-51` and `151-153`, `record_turns.rs:271-273` and `referee_messages.rs:31-33`.
  7. The idle pair (`script(Vec::new())`) repeats in `seat_faults.rs:29-30`, `166-167`, `286-287`, `410-411`, and `game_end.rs:168-169`.
* **How to Fix**:
  1. Move `play_british_turn`, `not_started`, `falls` and a `scripted_seats(&job, script)` helper into `common/games.rs`.
  2. Move the condition builders into `common/milestones.rs`.
  3. Make `victory_hex` in `common/records.rs` public, with a `victory_points` argument.

### [🟡 Major] TEST-023: Seat-program fakes and tool or repository harness code are copied across files
* **Location**: `crates/ai_gym/tests/tool_play.rs:193-195` (`repeatable_forfeit_is_told_without_the_mark`) and the sites below
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  let answer = r#"{"type":"failed","code":"STUCK","message":"out of ideas","steps":[]}"#;
  let reaction = format!("printf '%s\\n' '{answer}'");
  let program = write_reacting_seat(&bench.directory, "stuck", &job(small_war()), &reaction);
  ```
* **What's Wrong** (a wire-format or seat-start change must be made in several places):
  1. The "print this answer" reaction is `print` in `process_seat_faults.rs:80-82`, and is inlined in `tool_play.rs:194` and `tournament_results.rs:178`.
  2. The forwarding `exec` script is in `tool_play.rs:289` (variant at `258-261`) and `tournament_run.rs:191-192`.
  3. Spawning a `ProcessSeat` of this build with a 60 s limit is `process_seat` in `seat_equality.rs:20-21, 50-60` and the closure `start` in `seat_protocol.rs:24-25, 190-200`.
  4. Reading the head commit is in `tool_tournament.rs:175, 195` and `tournament_run.rs:132, 212, 231`, besides `common/scratch_repository.rs:108`.
  5. Loading `BORDER_MILESTONES` into a plan is in `tournament_results.rs:200-204` and `tournament_run.rs:95-98`.
  6. Parsing `--format json` output is in `tool_play.rs:25-27`, `tool_score.rs:50-52`, `tool_tournament.rs:26-28` and `tool_arguments.rs:155`.
* **How to Fix**:
  1. Add `answer_with(line)` (or `write_failing_seat`) and `write_forwarding_seat(directory, name, preamble)` to `common/seat_programs.rs`.
  2. Put `spawn_build_seat(name, scenario, seed)` in an ungated module such as `common/tool.rs`, because `seat_programs.rs` is `#[cfg(unix)]` and its callers are not.
  3. Add `ScratchRepository::head_commit()`, `with_border_milestones(&mut plan, directory)` in `common/tournaments.rs`, and a generic `parse_output<T>` in `common/tool.rs`.

### [🟡 Major] TEST-024: `tournament_run.rs` holds several jobs
* **Location**: `crates/ai_gym/tests/tournament_run.rs:1-245` (whole file)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  //! What a tournament settles around its games: the record files, the baseline of the run and the
  //! entries it leaves out (design §2.2.4; G-6, INV-5, INV-9).
  ```
* **What's Wrong** (breaks "one job per file"):
  1. The file covers record files (lines 22-87), the milestone file's play values (89-103), baseline and revision entries (105-186), and program seats by identity file (188-245).
  2. The record-file tests need no repository or seat build, while the rest do.
* **How to Fix**:
  1. Split into `tournament_records.rs` (record files and the milestone-value test that reads them) and `tournament_baseline.rs` (baseline, exclusions and identity files).
  2. Move `plan_with_records` and `written_record` to `common/tournaments.rs`, since both new files use them.

### [🟡 Major] TEST-025: The build plan drops the single-game cost comparison of G-8
* **Location**: `BuildPlan` (live checks); `docs/openspec/specs/ai_gym/design.md` §4.3.3 "Cost (G-8)" row and §1.3 G-8
* **Auditor(s)**: `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```text
  BuildPlan: "wall time of 32 and 40 game tournaments"
  Design 4.3.3: "Wall time of one real-pack game in process and through process seats, of the 32-game tournament and of the 40-game candidate tournament."
  ```
* **Coverage Gap**:
  1. The limit of three times is the only G-8 measure of process-seat overhead, and the two tournament times cannot show it.
  2. G-8 is a `probe` goal with no unit test, so the plan as written leaves that half of it unmeasured.
* **Recommended Tests**:
  1. Add one release-build pair on the real pack with the same seed, each timed: `ai-gym play ... --allies x=self --axis x=self`, and the same with `x=<release ai-gym path>` on both sides.
  2. Record both times and the ratio in `handoff_notes.md`. No automated timing test is needed.

### Minor / Nit Findings

Paths are relative to `crates/ai_gym/tests/` unless they name another document.

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-026 | `record_file.rs:16-18` (`record_json`) | Going through `Value` hides the order in which the gym writes fields (§2.3.1). | Compare the bytes of two record files of one game, and the positions of a few keys. |
| TEST-027 | `record_turns.rs:201-219` (`forces_of_a_controlled_minor_count_for_the_power`) | One ship cannot tell ship counting from task-force counting, and the name does not mention ships. | Put two ships in the convoy and split the ship check into its own test. |
| TEST-028 | `seat_builder.rs:237-247` (`baseline_that_is_not_clean_is_refused`) | Only the error code is checked, although §2.6 asks for a message saying to commit first. | Assert that the message contains "commit". |
| TEST-029 | `history_outcomes.rs:126-136` (`broken_game_meets_only_what_was_decided`) | A constant note passes, although §2.4 says what the `victor` and "never" notes report. | At least assert that the `victor` note differs between a round-limit stop and a forfeit. |
| TEST-030 | `tournament_games.rs:112-126` (`reversed_entries_play_the_same_games_with_negated_margins`) | Sorting by name and by entry order both pass (`SPEC_AMBIGUITY`; §2.2.4 reads as by name). | Settle the meaning; if by name, drop the sort and give one plan unsorted seeds. |
| TEST-031 | `tournament_games.rs:77-80` (`seat_kinds_of_one_build_are_equal_contestants`) | The guard fails if a new AI version gains no points against an idle seat. | Compare kept steps or records to show the seats played, or drop the guard. |
| TEST-032 | `process_seat_faults.rs:24,67-70,172` (`SHORT`); `tool_play.rs:213-214` | On a loaded machine the shell seat's greeting can miss the 2 s limit. | Raise the limit to about 5 s. |
| TEST-033 | `common/seat_programs.rs:76-88` (`write_idle_seat`); `tool_play.rs:281` | Exact JSON matching and a strict name prefix reject behavior the contract allows. | Match `*'"play"'*` and `*'"stop"'*`, and assert the name appears before the complaint. |
| TEST-034 | `common/scratch.rs:25` (`ScratchDirectory::new`); `seat_protocol.rs:62-69` (`RawSeat::ask`) | A leftover directory can be reused, and a silent seat hangs the run. | Use `create_dir` with the next number, and kill the `RawSeat` process after a generous limit. |
| TEST-035 | `tool_arguments.rs:140-174`; `seat_protocol.rs:183-219`; `seat_equality.rs:97-135` | Accepted names, a `Mismatch` refusal and `InProcessSeat` contract tests sit in files for other jobs. | Move them to `tool_play.rs` or `entry_names.rs`, `seat_faults.rs` and `in_process_seat.rs`. |
| TEST-036 | `record_file.rs:94-123` (`record_writes_absent_commits_as_null_and_steps_in_the_protocol_form`) | One test covers both null commits and the step wire form. | Split it into two tests. |
| TEST-037 | `seat_faults.rs:46-50,66-70`; `seat_protocol.rs:89-164`; `record_events.rs:59-63,73-76` | The unit choice, the `hello` request and the morale-collapse event are repeated. | Add `rear_unit_of(entry_name)`, `RawSeat::greeted()` and `collapse(nation)`. |
| TEST-038 | `process_seat_faults.rs:79-82` (`print`) | The function prints nothing; it returns a shell command. | Rename it to `print_command` when moving it to `common/`. |
| TEST-039 | `common/tool.rs:36-44` (`ToolBench::with_scenario`); `common/seat_programs.rs:44-50` (`starting_hash`) | Each has one caller inside its own file, and `allow(dead_code)` hides this. | Fold `with_scenario` into `new` and make `starting_hash` private. |
| TEST-040 | `BuildPlan` (live checks) | The live checks omit what must be observed, so a run that only finishes could pass. | Point the plan at the design §4.3.3 table, or add its observations. |
| TEST-041 | `BuildPlan`; design §4.3.1 | Lint, workspace and INV-7 gates are counted as unit tests, so they can be skipped unnoticed. | Name those gates as a separate step and add no tests for them. |

## Not Verified (check before the test lock; not counted as findings)

No test has yet run past its first unimplemented call, so a wrong fixture assumption would appear only in the Green phase. `test-fidelity` could not confirm these within its read scope:

1. **Seed list rules.** `tool_play.rs:39` expects `1940,1938..1939` to give results in ascending order, and `tool_arguments.rs:72` expects `1,1` to be refused. The design only says "as `standard-ai-batch` reads them". If that tool keeps the given order or accepts repeats, both tests reject compliant code.
2. **State hash and seed.** `seat_protocol.rs:204` expects a seat with another seed to fail as `Mismatch`, which holds only if the state hash of a fresh engine depends on the seed.
3. **Advance after an attack.** `record_events.rs:136-148` needs the attacker to enter Ostend when it destroys the weak garrison, with no fixture assertion for it.
4. **Engine-dependent fixtures.** Embarking without a port (`record_position.rs:149`), queuing many items on one hex (`:182`) and the overflow in `unplayable_bundle` were not confirmed against the engine.
