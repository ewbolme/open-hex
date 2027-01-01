---
sdd_report_id: TAR-standard_ai
sdd_subsystem_id: standard_ai
review_dispatch: "batch; peak 4/4; eligible 4; none (results delivered grouped)"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/europe_atlantic_harness/tests/ai_first_rounds.rs
  - crates/europe_atlantic_harness/tests/ai_full_game.rs
  - crates/europe_atlantic_harness/tests/ai_hash_parity.rs
  - crates/standard_ai/tests/advance_orders.rs
  - crates/standard_ai/tests/air_orders.rs
  - crates/standard_ai/tests/batch.rs
  - crates/standard_ai/tests/common/mod.rs
  - crates/standard_ai/tests/common/planning.rs
  - crates/standard_ai/tests/common/scenario.rs
  - crates/standard_ai/tests/common/tool.rs
  - crates/standard_ai/tests/common/watched_engine.rs
  - crates/standard_ai/tests/directives.rs
  - crates/standard_ai/tests/fog_of_war.rs
  - crates/standard_ai/tests/ground_orders.rs
  - crates/standard_ai/tests/high_command_orders.rs
  - crates/standard_ai/tests/match_records.rs
  - crates/standard_ai/tests/match_runner.rs
  - crates/standard_ai/tests/naval_orders.rs
  - crates/standard_ai/tests/planner_errors.rs
  - crates/standard_ai/tests/standing_order_summary.rs
  - crates/standard_ai/tests/strategic_candidates.rs
  - crates/standard_ai/tests/strategic_industry.rs
  - crates/standard_ai/tests/strategic_production.rs
  - crates/standard_ai/tests/strategic_production_placement.rs
  - crates/standard_ai/tests/strategic_refit.rs
  - crates/standard_ai/tests/strategic_research.rs
  - crates/standard_ai/tests/strategic_upkeep.rs
  - crates/standard_ai/tests/tool_output.rs
  - crates/standard_ai/tests/tool_seed_list.rs
  - crates/standard_ai/tests/turn_player.rs
  - crates/standard_ai/tests/turn_player_faults.rs
  - crates/standard_ai/tests/wartime_economy.rs
  - crates/standard_ai/tests/wasm_parity.rs
---

# Test Audit Report: `standard_ai`, iteration 1 (Red phase, before Green)

## Audit Summary

**Verdict: CHANGES_REQUESTED.** 1 Blocker, 19 Major, 13 Nit.

* **Blocker:** one test cannot fail for the rule it covers (TEST-001).
* **Fix before Green:** TEST-002, TEST-003 and TEST-004 may reject code that follows the design. TEST-004 needs a one-line clarification in `design.md` §2.3.2. No Blocker depends on it, so this is not escalated as a spec conflict.
* **Coverage gaps:** TEST-005 to TEST-019 are cases where a wrong implementation would still pass.
* **Maintainability:** TEST-020.
* **Links between findings:** the transport-at-sea case in TEST-013 depends on the TEST-004 clarification. The replay-mismatch check in TEST-018 needs the test seam from TEST-007. Check the first unverified point below before applying TEST-021.
* **Basis:** static reading only. Nothing was compiled or run. The production files are failing stubs, so "passes" means that a finished but wrong implementation would pass.

Tier notes:

* `sdd-egm-code-auditor-eval-rigor`: 🟢 FAST_PASS: No eval files to audit.
* `sdd-egm-code-auditor-practical-verification`: the verification plan and tests are proportionate to the cut (two Nits, no test change).
* All 33 target files are new in this cut and were audited in full. `crates/europe_atlantic_harness/tests/common/mod.rs` is imported by harness tests but was not in the target list.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
|---|---|---|---|---|
| TEST-001 | 🔴 Blocker | test-rigor | `wartime_economy.rs:80-94` | Wartime queue test passes when the capacity rule is ignored |
| TEST-002 | 🟡 Major | test-fidelity | `match_records.rs:74-88` | Power-turn count rejects a game won in mid-turn |
| TEST-003 | 🟡 Major | test-fidelity | `match_records.rs:95-100` | Test fixes a power order the design does not state |
| TEST-004 | 🟡 Major | test-fidelity | `naval_orders.rs:137-165,297-311` | Naval duty tests need a class rule the design omits |
| TEST-005 | 🟡 Major | test-rigor | `ai_full_game.rs:100-120` | G-4 checks pass when no power meets the condition |
| TEST-006 | 🟡 Major | test-rigor | `match_runner.rs:42-43`, `match_records.rs` | Several match summary values are never compared with truth |
| TEST-007 | 🟡 Major | test-rigor | `batch.rs:103-108` | Runner and batch failure codes are untested |
| TEST-008 | 🟡 Major | test-rigor | `directives.rs:41-58` | Posture thresholds, reach and strength weighting lack boundaries |
| TEST-009 | 🟡 Major | test-rigor | `ground_orders.rs:66-88` | Garrison trigger and own-hex definition are half tested |
| TEST-010 | 🟡 Major | test-rigor | `advance_orders.rs:57-72` | Nearest-target test offers only one victory hex |
| TEST-011 | 🟡 Major | test-rigor | `ground_orders.rs:145-334` | Ground plans may leave most units idle and pass |
| TEST-012 | 🟡 Major | test-rigor | `air_orders.rs:202-224` | Bomber factory target never differs from capture target |
| TEST-013 | 🟡 Major | test-rigor | `naval_orders.rs:53-59,202-207,313-320` | Sender duty, guidance distance and transport at sea untested |
| TEST-014 | 🟡 Major | test-rigor | `strategic_candidates.rs:44-50` | Order of economy candidates is untested |
| TEST-015 | 🟡 Major | test-rigor | `strategic_refit.rs:66-77` | No control that up-to-date units skip refit |
| TEST-016 | 🟡 Major | test-rigor | `standing_order_summary.rs:194-208` | Summary overflow text rule is untested |
| TEST-017 | 🟡 Major | test-rigor | `ai_first_rounds.rs:63-89` | Real-pack summary check is weaker than documented |
| TEST-018 | 🟡 Major | test-rigor | `tool_output.rs:69-192` | Loose token checks accept wrong text output |
| TEST-019 | 🟡 Major | test-rigor | `turn_player.rs:205-230`, `turn_player_faults.rs` | Live stage lacks victory and engine-fault tests |
| TEST-020 | 🟡 Major | test-maintainability | `turn_player.rs:60-69` and others | Helpers and fixtures are copied across test files |
| TEST-021 | 🟢 Nit | test-rigor | `turn_player.rs:180-200` | Validation is not tied to the applied action |
| TEST-022 | 🟢 Nit | test-rigor | `strategic_industry.rs`, `turn_player.rs` | Four smaller branches have no case |
| TEST-023 | 🟢 Nit | test-rigor | `tool_seed_list.rs:62-72` | Echoing the whole seed list would pass |
| TEST-024 | 🟢 Nit | test-rigor | `turn_player.rs:252-262` | Serialized turn report form is untested |
| TEST-025 | 🟢 Nit | test-fidelity, test-maintainability | `strategic_refit.rs:17-22` | Fixture comment names the wrong city hex |
| TEST-026 | 🟢 Nit | test-fidelity | `common/tool.rs:130-138` | Pack writer silently drops deposits |
| TEST-027 | 🟢 Nit | test-fidelity | `common/tool.rs:39-44` | Pack directories persist between test runs |
| TEST-028 | 🟢 Nit | test-maintainability | `batch.rs:71-86`, `air_orders.rs:199-224` | Two tests each check a second, unnamed behaviour |
| TEST-029 | 🟢 Nit | test-maintainability | `naval_orders.rs`, `watched_engine.rs` | Blocks are repeated within two files |
| TEST-030 | 🟢 Nit | test-maintainability | `tool_output.rs:194-206` | Scenario-loading cases are split across two files |
| TEST-031 | 🟢 Nit | test-maintainability | `common/scenario.rs:94-183,618-761` | Shared scenario module does more than one job |
| TEST-032 | 🟢 Nit | practical-verification | Build plan, item 4 | Node trials do not say how Node reaches Rust |
| TEST-033 | 🟢 Nit | practical-verification | Build plan, items 2a, 4, 5 | Cost reading should precede tuning and be kept |

## Blocker

### [🔴 Blocker] TEST-001: The wartime queue test passes when the capacity rule is ignored
* **Location**: `crates/standard_ai/tests/wartime_economy.rs:80-94` (`the_wartime_queue_is_sized_from_the_capacity_that_is_left`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let guaranteed = 500 * i64::from(100 - WARTIME_NON_PRODUCTION_CAPACITY_PERCENT) / 100;
  assert!(
      (items_for(guaranteed)..=items_for(500)).contains(&items),
  ```
* **What's Wrong**:
  1. Design §2.3.1 sizes the wartime queue from the capacity that upkeep, research, industry and refit leave.
  2. The accepted range includes `items_for(500)`, the value for the whole capacity. A planner that never subtracts the other spending returns exactly that and passes.
  3. This is the only test of the rule.
* **How to Fix**:
  1. Apply the non-production candidates to the engine, as the test above this one does, and read the remaining `available_ic`.
  2. Assert the following.

     | Input | Expected Result |
     |---|---|
     | Remaining capacity after non-production candidates | `items == items_for(remaining)` |
     | Fixture premise check | `items_for(remaining) < items_for(500)` |

## Major: tests that may reject correct code

### [🟡 Major] TEST-002: The power-turn count rejects a game won in mid-turn
* **Location**: `crates/standard_ai/tests/match_records.rs:74-88` (`totals_agree_with_the_step_log`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let steps = summary.steps.as_ref().expect("the step log is kept");
  let ended_turns = steps.iter().filter(|step| **step == ReplayStep::EndTurn);
  assert_eq!(u64::from(summary.power_turns), ended_turns.count() as u64);
  ```
* **What's Wrong**:
  1. The equality holds only when `end_turn` closed the last power turn. §2.2.4 allows a victory after any applied action, and INV-5 excludes a game with a victor from the states that accept `end_turn`.
  2. The `short_war` fixture ends by taking Berlin, so it is likely to end in mid-turn. A correct runner then has one more power turn than `EndTurn` steps.
  3. Whether the engine resolves capitulation on capture or only in `end_turn` was not verified, so this is not rated a Blocker.
* **How to Fix**:
  1. Expect the `EndTurn` count, plus 1 when the last kept step is not `EndTurn`.
  2. Alternatively, make the exact comparison on a `round_limit` game, which always stops after an `end_turn`.

### [🟡 Major] TEST-003: The test fixes an order of `power_activity` that the design does not state
* **Location**: `crates/standard_ai/tests/match_records.rs:95-100` (`activity_of_the_powers_adds_up_to_the_game`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  .map(|activity| activity.major_power_id.as_str())
  .collect();
  assert_eq!(powers, ["germany", "uk"]);
  ```
* **What's Wrong**:
  1. §2.2.5 gives `power_activity` no order. A correct runner that lists powers in turn order gives `["uk", "germany"]` and fails.
* **How to Fix**:
  1. Sort the names or compare them as a `BTreeSet`.
  2. If identifier order is intended, state it in §2.2.5 and keep the assertion.

### [🟡 Major] TEST-004: Naval tests require duties by ship class, which the design's definition of "free" omits (SPEC_AMBIGUITY)
* **Location**: `crates/standard_ai/tests/naval_orders.rs:137-165` (`task_forces_on_station_get_the_duty_of_their_class`) and `:297-311` (`a_hostile_route_beyond_the_raid_reach_is_left_alone`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  for (case, sea_hex, raids) in [("within", within, true), ("beyond", beyond, false)] {
      let mut bundle = two_seas(48);
      add_task_force(&mut bundle, "raider", SUBMARINE, UK_MAIN, sea_hex);
      let orders = orders_of_uk_main(bundle);
      assert_eq!(!orders.is_empty(), raids, "{case}: {orders:?}");
  ```
* **What's Wrong**:
  1. §2.3.2 calls a task force free when it has no duty this turn and has a sea route to the convoy route. Ship class is required only for assembly from port.
  2. Read literally, the lone submarine is free for the escort duty of `allied_route`, which sorts before `axis_route`. It then gets an escort order, and the "raider" and "beyond" cases fail.
  3. The tests' reading is the sensible one, but the written text permits the other.
* **How to Fix**:
  1. Keep the tests.
  2. Amend §2.3.2 so that a task force is free for a duty only if it holds a ship suitable for that duty.

## Major: coverage gaps

### [🟡 Major] TEST-005: G-4 checks on the real pack pass when no power meets the condition
* **Location**: `crates/europe_atlantic_harness/tests/ai_full_game.rs:100-120` (`powers_at_war_produce_and_do_research`, `powers_with_land_contact_attack`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  if activity.rounds_with_land_contact >= ROUNDS_THAT_OBLIGE {
      assert!(activity.ground_attacks > 0, "seed {seed}: {activity:?}");
  }
  ```
* **Coverage Gap**:
  1. If the counters stay below 10 (miscounted, or reach computed too short), no assertion runs and G-4 is reported as met.
  2. The small-war test requires only land contact above 0.
* **Recommended Tests**:
  1. In every game, assert that at least one power meets each condition.
  2. Better, name the expected powers, for example that Germany has at least 10 rounds at war and 10 with land contact.

### [🟡 Major] TEST-006: Several `MatchSummary` values are never compared with a true value
* **Location**: `crates/standard_ai/tests/match_runner.rs:42-43` (`a_game_ends_with_a_victor`); `crates/standard_ai/tests/match_records.rs:92-130,198-217` (`activity_of_the_powers_adds_up_to_the_game`, `round_digests_add_up_to_the_game`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert!(summary.allied_victory_points.is_some());
  assert!(summary.axis_victory_points.is_some());
  ```
* **Coverage Gap**: each of these defects passes.
  1. Victory points always 0, or swapped between the sides, in the summary or the digests. The tool tests compare `run_match` only with itself.
  2. `dropped_candidates` and `degraded_objectives` always 0. No test reads either summary field, or `PowerTurnReport.degraded_objectives`.
  3. Ground attacks credited to the wrong power, because only the sum is checked.
  4. `rounds_at_war` counting every round, and `rounds_with_land_contact` copying it. No runner game has a peaceful power or a war without contact.
* **Recommended Tests**:
  1. Replay the kept steps and compare both totals with the engine's `victory_points`. Compare the last digest with the final totals.
  2. Play the same game by hand with `play_power_turn` and `end_turn`, and compare summed report counters and per-power attacks.
  3. Add the following games.

     | Input | Expected Result |
     |---|---|
     | A game at peace | `rounds_at_war == 0` |
     | A war with the enemy out of reach | `rounds_at_war > 0`, `rounds_with_land_contact == 0` |

### [🟡 Major] TEST-007: Runner and batch failure codes are untested
* **Location**: `crates/standard_ai/tests/batch.rs:103-108` (`a_failed_start_does_not_stop_the_batch`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert!(matches!(failed.outcome, MatchOutcome::Failed { .. }));
  assert_eq!(failed.final_turn, None);
  ```
* **Coverage Gap**:
  1. The only failed game fails before its first turn, and its code is not checked.
  2. No test covers `ReplayMismatch` (with `replay_verified: Some(false)`), `GameDidNotEnd`, `WorkerFailed` or `IntegerOverflow`.
  3. No test covers a game that fails midway, where §2.2.5 requires the round, the power and the counters so far.
  4. A runner that sets `replay_verified` to `Some(true)` without comparing hashes passes every test that reads the field.
* **Recommended Tests**:
  1. Assert the code of the failed start.
  2. Put the replay comparison and the game loop behind small crate-internal functions, generic over the engine or taking a step log.
  3. Unit-test them with the following.

     | Input | Expected Result |
     |---|---|
     | Altered step log | `replay_verified: Some(false)`, `Failed` with `ReplayMismatch` |
     | Fault in the middle of a game | `Failed` with code, round, power and counters so far |
     | Engine that never declares a victor | `GameDidNotEnd` |
     | Worker that panics | `WorkerFailed` |

  4. Where a code cannot be reached (§2.2.5 says so of `GameDidNotEnd`), record that in the test file.

### [🟡 Major] TEST-008: Posture thresholds, reach and strength weighting have no boundary tests
* **Location**: `crates/standard_ai/tests/directives.rs:41-58` (`posture_follows_the_situation_of_the_theatre`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// ratio is the ratio of the strengths, and each case lies far from the limits of its row.
  ```
* **Coverage Gap**: the cases use ratios 2.0, 1.0 and 0.5 and distances of 3 or about 14, so each of these mutations passes.
  1. `>` instead of `>=` at 1.5 and 0.8, or moderately different thresholds.
  2. A reach limit of 5 or 12 instead of 8.
  3. Counting spotted enemies beyond 8 hexes.
  4. Counting own units that have no route to a hostile hex.
  5. Ignoring attack and defence values, because both fixture ground types have the same values.
* **Recommended Tests**: build the cases from the `tuning` constants.

  | Input | Expected Result |
  |---|---|
  | Strength ratio exactly 1.5 | `Offensive` |
  | Just below 1.5 | `Balanced` |
  | Exactly 0.8 | `Balanced` |
  | Just below 0.8 | `Defensive` |
  | Hostile hex at route length `LAND_REACH_DISTANCE` | In reach |
  | Route length one more | Not in reach |
  | Spotted enemy just outside the counting distance | Not counted |
  | Own unit cut off from every hostile hex | Not counted |
  | Two unit types, equal strength, different combat values | Ratio follows the combat values |

### [🟡 Major] TEST-009: The garrison trigger and the "own hex" definition are only half tested
* **Location**: `crates/standard_ai/tests/ground_orders.rs:66-88` (`a_garrison_entrenches_and_stays_out_of_the_objectives`, `a_unit_on_a_safe_victory_hex_is_free`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let mut bundle = front_with_units(&[(12, 1), (12, 2)]);
  add_city(&mut bundle, at(12, 1), "York", 3);
  ```
* **Coverage Gap**:
  1. A garrison is due near a hostile hex **or** a spotted hostile ground unit. Every garrison case has a hostile hex in range, so dropping the second condition passes.
  2. The limit of 4 hexes is not tested at its edge.
  3. An own hex includes a controlled minor's hexes and excludes an allied major power's. No fixture has a minor nation, and no test uses an allied power's hex.
* **Recommended Tests**:

  | Input | Expected Result |
  |---|---|
  | Hostile unit on British ground near York, no hostile hex within 4 | Garrison |
  | Victory hex at distance 4 | Garrison |
  | Victory hex at distance 5 | Unit is free |
  | Victory hex of a controlled minor | Garrison |
  | Victory hex of an allied major power | No garrison |

  Apply the controlled-minor and allied-power cases to a production port or a hop airfield too.

### [🟡 Major] TEST-010: The "nearest victory hex" test has only one victory hex to choose
* **Location**: `crates/standard_ai/tests/advance_orders.rs:57-72` (`the_advance_goes_to_the_nearest_hex_with_victory_points`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let mut bundle = wide_land(unit_hex);
  give_hexes(&mut bundle, "germany", vec![at(2, 11)]);
  ```
* **Coverage Gap**:
  1. The second German hex has no victory points, so Berlin is the only candidate.
  2. A planner that picks the farthest or most valuable victory hex passes. So does one that measures straight-line distance instead of the land route that §2.3.2 requires.
* **Recommended Tests**: assert the direction of advance in both cases.

  | Input | Expected Result |
  |---|---|
  | Two hostile victory hexes, the nearer one with fewer points | Advance on the nearer |
  | Nearer in a straight line but farther by land because of water | Advance on the nearer by land |

### [🟡 Major] TEST-011: Ground plan tests accept plans that leave most units idle or misplaced
* **Location**: `crates/standard_ai/tests/ground_orders.rs:145-153,195-215,300-334` (`every_free_unit_is_assigned_once`, `a_defensive_theatre_holds_and_entrenches_own_hexes`, `a_ground_plan_keeps_to_the_caps_of_the_executor`, `units_beyond_the_caps_are_the_farthest_from_the_enemy`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert!(!named.is_empty());
  let (mut farthest_named, mut nearest_left_out) = (0, u32::MAX);
  ```
* **Coverage Gap**:
  1. With 160 units, a plan that orders only the nearest unit passes both cap tests. If every unit is named, the "farthest" test checks nothing.
  2. `units_without_orders` is checked for wings only, never for ground units.
  3. A defender may hold any own hex, even far in the rear; only Berlin is excluded.
  4. The split of free units "by distance" is unchecked, so sending each unit to its farthest target passes.
* **Recommended Tests**:
  1. Assert that units are left out only when the plan is at a cap.
  2. Play the crowded defence and assert that `units_without_orders` equals the number of units not named.
  3. Assert that two defenders without a victory hex hold the own hexes nearest the enemy.
  4. Use two well-separated targets and units and assert each assignment.

### [🟡 Major] TEST-012: Strategic bombers are never tested with the factory hex away from the capture target
* **Location**: `crates/standard_ai/tests/air_orders.rs:202-224` (`strategic_bombers_need_factories_to_bomb`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(order.directive, expected_kind, "{case}");
  assert_eq!(order.target_hex, BERLIN, "{case}");
  ```
* **Coverage Gap**:
  1. The rule is to bomb the nearest hostile hex with factories in range, else interdict around the target. Berlin is both the target and the only factory hex.
  2. A planner that only asks whether the capture target has factories passes. No case checks "nearest".
  3. The rule that a wing with no target stays, even with an airfield in ferry range, is untested.
* **Recommended Tests**:

  | Input | Expected Result |
  |---|---|
  | Capture target without factories, another hostile hex in range with factories | Bomb the factory hex |
  | Two factory hexes at different distances | Bomb the nearer |
  | No target, airfield within ferry range | No rebase |

### [🟡 Major] TEST-013: Naval duties miss the sender case, the guidance distance and a transport at sea
* **Location**: `crates/standard_ai/tests/naval_orders.rs:53-59,202-207,313-320` (`two_seas`, `a_distant_task_force_sails_to_its_route_before_any_is_assembled`, `an_unsuitable_ship_gets_no_duty`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// A transport is neither an escort nor a raider, at sea or in port.
  #[test]
  fn an_unsuitable_ship_gets_no_duty() {
      let mut bundle = two_seas(24);
      add_port_ship(&mut bundle, "transport", TRANSPORT, UK_MAIN, PLYMOUTH);
  ```
* **Coverage Gap**:
  1. Britain is only ever the receiver of a route, so ignoring routes that the power sends passes.
  2. The distant fleet may be ordered to any hex further west. §2.3.2 requires a hex within the executor's guidance distance.
  3. The transport test claims "at sea or in port" but covers only port.
  4. No case has two routes, so route order and "no second duty this turn" are untested.
  5. No test plays a naval order through the engine.
* **Recommended Tests**:

  | Input | Expected Result |
  |---|---|
  | A route that Britain sends | Escort duty assigned |
  | Task force far from its route | Sailing hex within the executor's guidance limit |
  | Transport task force on station (depends on TEST-004) | No order |
  | Two routes, one fleet | Only the first route by identifier is served |
  | Two routes, two fleets | Each fleet gets one duty |
  | A naval turn played through the engine | Convoy mission among applied steps, no degraded objective |

### [🟡 Major] TEST-014: The order of economy candidates is untested
* **Location**: `crates/standard_ai/tests/strategic_candidates.rs:44-50` (`decision_answers_come_before_economy_actions`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(decision_answers(&candidates[..1]), [("aid_offer", "take")]);
  assert_eq!(decision_answers(&candidates[1..]), []);
  ```
* **Coverage Gap**:
  1. §2.2.2 and §2.3.1 fix the order after decisions as upkeep, production, research, industry, refit. Candidates are applied until capacity runs out, so order decides what is paid for.
  2. Any shuffle of the economy rules passes.
* **Recommended Tests**:
  1. Use a scenario in which every rule proposes something.
  2. Map each candidate to its rule number and assert that the sequence is sorted and contains all six rules.

### [🟡 Major] TEST-015: No control shows that refit leaves up-to-date units alone
* **Location**: `crates/standard_ai/tests/strategic_refit.rs:66-77` (`outdated_units_out_of_supply_or_beside_an_enemy_are_not_refitted`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  /// Of four outdated units only the one in supply and away from the enemy is refitted; an up-to-date
  /// unit would not be, which the other test files see as a plan without refits.
  ```
* **Coverage Gap**:
  1. The comment is wrong: no other test file asserts that a plan has no refits.
  2. All three tests here set every unit to the oldest tier first. A planner that refits every supplied unit regardless of tier passes and wastes capacity each turn.
  3. Port ships are never outdated or refitted.
* **Recommended Tests**:

  | Input | Expected Result |
  |---|---|
  | `modern_britain` with a unit and a wing, without `outdate_forces` | No refits |
  | Outdated port ship in supply | Refit proposed |

  Correct the comment.

### [🟡 Major] TEST-016: The overflow rule of `objectives_summary` is untested
* **Location**: `crates/standard_ai/tests/standing_order_summary.rs:194-208` (`summaries_stay_within_their_caps`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let length = entry.objectives_summary.len();
  assert!(length <= MAX_OBJECTIVES_BYTES, "{length} bytes");
  ```
* **Coverage Gap**:
  1. §2.4 says a summary that cannot name all targets names the highest-scored ones and ends with the count of the rest. An empty string or a blind cut passes.
  2. The required statement in `national_intent` of whether the power is at war is not checked.
* **Recommended Tests**:
  1. In the wordy scenario, assert that an offensive entry is not empty, names the coordinates of the best target and ends with the number of targets left out.
  2. Assert that the intent differs between the war and peace versions of one scenario.

### [🟡 Major] TEST-017: The real-pack summary check is weaker than its doc comment
* **Location**: `crates/europe_atlantic_harness/tests/ai_first_rounds.rs:63-89` (`every_power_turn_leaves_a_sound_command_tree_and_a_summary`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert!(!summary.theater_directives.is_empty(), "{power}");
  ```
* **Coverage Gap**:
  1. The comment promises one entry per theatre, and G-6 and INV-7 require the caps of §2.4.
  2. One entry for a power with several theatres passes, as does a summary over the byte caps or with priority 0.
  3. This is the only check of report summaries on the real pack.
* **Recommended Tests**:
  1. Compare the entry identifiers with the power's `TheaterBranchCommand` nodes from the role topology.
  2. Assert the text caps, priorities from 1 to 5 and the serialized size.

### [🟡 Major] TEST-018: Text output and timings are checked by loose tokens
* **Location**: `crates/standard_ai/tests/tool_output.rs:69-98,119-141,145-154,164-192` (`text_output_has_one_line_per_game_and_a_closing_line` and the digest, failure and timing tests)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert!(closing_line.contains('2'), "two games: {closing_line}");
  ```
* **Coverage Gap**: §2.2.6 fixes the content of each line, and these defects pass.
  1. A closing line with wrong counts of victories, limited games or failures.
  2. A game line without the final round.
  3. Digest lines with no scores, attack counts or fallen nations; only indentation is checked.
  4. A failed line without the error code or message.
  5. Timing lines without any time.
  6. `replay MISMATCH` and its exit code 1, which no test reaches.
  7. Short tokens such as "5" can match inside the 64-digit hash.
* **Recommended Tests**:
  1. Use distinctive seeds and remove the hash before searching for numbers.
  2. Add the final round and the error code to the expected tokens.
  3. Compare each digest line with its `RoundDigest`, and the closing line with expected counts for a win, a limited and a failed batch.
  4. Require three numbers in a timing line after seed and scenario are removed.
  5. Test the mismatch line and exit code through the seam of TEST-007.

### [🟡 Major] TEST-019: The live stage lacks a victory test and an engine-fault test
* **Location**: `crates/standard_ai/tests/turn_player.rs:205-230` (`a_victory_in_the_strategic_stage_stops_the_turn`); `crates/standard_ai/tests/turn_player_faults.rs:112-129,172-190` (`a_stage_that_never_closes_is_reported`, `the_steps_of_an_error_reproduce_the_session`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(error.code, StandardAiErrorCode::EngineFault);
  assert_eq!(error.stage_on_return, None);
  ```
* **Coverage Gap**:
  1. Victory is tested only in the strategic stage. A player that continues to further theatres after a live victory, or reports `match_ended: false`, passes.
  2. Every live-stage fault whose code is checked is a `TacticalFault`. A failed `active_fow_view` in step 5 is never injected, and no test checks the code of a failed garrison action.
  3. §2.5 requires the message of an error with `stage_on_return: None` to say that the session may be unusable. No test reads the message.
* **Recommended Tests**:

  | Input | Expected Result |
  |---|---|
  | Entry in `LiveExecution` with the victory decision | `match_ended`, no later action, no executed theatre |
  | Victory during a theatre's orders, two theatres (if the engine allows it) | Exactly one execution |
  | `ActiveFowView` fault in `LiveExecution` | `EngineFault`, no `finish_stage2` attempt, `end_turn` succeeds |
  | Garrison `ApplyAction` fault in `LiveExecution` | Same as above |
  | Any error with `stage_on_return: None` | Message says the session may be unusable |

## Major: maintainability

### [🟡 Major] TEST-020: Helpers and fixtures are copied across sibling test files
* **Location**: `crates/standard_ai/tests/turn_player.rs:60-69` (`is_strategic`) and `crates/standard_ai/tests/strategic_candidates.rs:15-24` (`is_decision_or_economy`); other sites below
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  fn is_decision_or_economy(candidate: &TurnAction) -> bool {
      matches!(
          candidate,
          TurnAction::Economy { .. }
              | TurnAction::Campaign {
  ```
* **What's Wrong**: `AGENTS.md` says "Never copy a helper", and `tests/common` already exists. Paths below are in `crates/standard_ai/tests/`.
  1. `is_strategic` and `is_decision_or_economy` have identical bodies.
  2. The default `TurnOptions` is written six times: `fog_of_war.rs:36-42`, `turn_player.rs:26-32`, `advance_orders.rs:117-120`, `air_orders.rs:303-306`, `turn_player_faults.rs:27-30`, `wartime_economy.rs:121-124`.
  3. The "one British unit before Berlin" scenario is built in `standing_order_summary.rs:28-33`, `high_command_orders.rs:24-32` and inline at `turn_player.rs:388-389`.
  4. `strategic_industry.rs:33-36` (`hex_id`) recomputes the index formula of `common/scenario.rs:289` with its own `MAP_WIDTH`.
  5. The research-investment pattern is matched in `turn_player.rs:151-159` and `match_records.rs:122-128`.
  6. The hex-owner lookup is repeated in `advance_orders.rs:124-125` and `ground_orders.rs:128-129`.
  7. The shared seed is redeclared in `match_records.rs:19` and written as `1939` in `match_runner.rs:18,56` and `wasm_parity.rs:18`.
* **How to Fix**:
  1. In `common/planning.rs`, keep `turn_options()`, `is_decision_or_economy()`, `is_research()` and `owner_in_view(view, hex)`.
  2. In `common/scenario.rs`, keep `attacking_britain_bundle()` and `hex_id(&bundle, coord)`, and have `hex_mut` call the latter.
  3. Use `MATCH_SEED` instead of `SEED` and the literals.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
|---|---|---|---|
| TEST-021 | `crates/standard_ai/tests/turn_player.rs:180-200` | The test shows that some validation preceded each application, not that the same action was validated. | Record actions in `WatchedEngine` and compare each applied action with the last validated one, after checking the executor point below. |
| TEST-022 | `crates/standard_ai/tests/strategic_industry.rs:87-105`, `turn_player.rs:350-383` | Untested: unaffordable mine, developed deposit, equal-priority theatre order, topology without a high-command role (INV-3). | Add one row or case for each. |
| TEST-023 | `crates/standard_ai/tests/tool_seed_list.rs:62-72` | A tool that prints the whole `--seeds` text for every fault passes without naming the entry. | For multi-entry lists, also assert that diagnostics lack the whole list. |
| TEST-024 | `crates/standard_ai/tests/turn_player.rs:252-262` | Nothing checks that a serialized `PowerTurnReport` leaves out `steps` (§2.2). | Serialize one report and assert its key set. |
| TEST-025 | `crates/standard_ai/tests/strategic_refit.rs:17-22` (`modern_britain`) | The doc comment puts the city at `(10, 0)`, but the code puts it at `(9, 0)`. | Correct the comment, or move the city if `(10, 0)` was intended. |
| TEST-026 | `crates/standard_ai/tests/common/tool.rs:130-138` (`economy_file`) | The pack writer drops deposits, so a future fixture with deposits would silently differ through the tool. | Assert that `bundle.economy.deposit_hexes` is empty. |
| TEST-027 | `crates/standard_ai/tests/common/tool.rs:39-44`, `tool_output.rs:197-199` | `CARGO_TARGET_TMPDIR` persists, so old pack files and the old archive survive into later runs. | Remove the directory and the archive file before writing. |
| TEST-028 | `crates/standard_ai/tests/batch.rs:71-86`, `air_orders.rs:199-224` | Each test also checks a second behaviour that its name does not state. | Split each into two tests named for their outcomes. |
| TEST-029 | `crates/standard_ai/tests/naval_orders.rs:260-263,291-294`, `common/watched_engine.rs:261-276` | The assembly destructuring and the injected refusal are each written twice. | Add `assembled_ships(&orders)` and `injected_refusal()`. |
| TEST-030 | `crates/standard_ai/tests/tool_output.rs:194-206`, `tool_seed_list.rs:75-105` | Scenario-loading cases are split between the output file and the seed-list file (borderline). | Move them into `tool_scenario.rs`, or rename `tool_seed_list.rs` to `tool_arguments.rs` and move the archive test there. |
| TEST-031 | `crates/standard_ai/tests/common/scenario.rs:94-183,618-761` | The 760-line module mixes wars, editing helpers, engine setup and the catalogue (borderline). | Move the unit, weather and staff catalogue into `common/catalog.rs` and shorten `front_bundle`. |
| TEST-032 | Build plan, item 4 | A Node program alone cannot drive the `wasm32` timing or obtain a real standing-order summary. | Use a throwaway release-built `wasm32` shim in the scratch directory that returns one report summary per timed turn. |
| TEST-033 | Build plan, items 2a, 4 and 5 | The full-heuristics cost reading is not placed before tuning (§1.3), and figures have no stated home. | Read median and worst times before tuning, and record them in the verification log and hand-off notes. |

## Unverified Points (Not Counted)

The auditors did not open upstream crates, so fixture assumptions about engine supply, sensors and costs are unverified. Check these when Green runs the tests.

1. `turn_player.rs:180-200` requires a `validate_action` call between any two `apply_action` calls, including the executor's own. §2.2.4 binds only candidates and garrison actions. If `tactical_executor` applies without validating each time, the test rejects correct code.
2. `strategic_production.rs:326-333` expects exactly 4 proposals, which holds only if 5,000 capacity can work on at least `MAX_PRODUCTION_QUEUE_LEN - 1` items.
3. `advance_orders.rs:34,98` rule out `CaptureHex` for advances, which is right only if the executor does not move toward a `CaptureHex` target on friendly ground.
4. The supply distances assumed by the "remote" and unsupplied-airfield fixtures were not checked.
5. If `pack_dir_to_openhex` refuses to overwrite an archive, `an_archive_is_played_like_its_directory` fails on every second run (see TEST-027).
