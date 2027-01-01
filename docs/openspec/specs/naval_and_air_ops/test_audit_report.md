---
sdd_report_id: TAR-naval_and_air_ops
sdd_subsystem_id: naval_and_air_ops
review_dispatch: "batch; peak 4/4; eligible 4; none"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/naval_and_air_ops/tests/landing_on_inactive_forces.rs"]
---

# Test Audit Report: `naval_and_air_ops`, Iteration 1

## Audit Summary

**Verdict: CHANGES_REQUESTED** with 1 Blocker, 18 Majors and 9 Nits. All paths are relative to the repository root.

The Blocker concerns how the parity hashes get into a write-locked test. It does not say the other assertions are wrong. No two auditors made opposing demands, and no finding needs a design clarification.

* **Audited:** test revision `cc014a1`, pre-Green (compile-only stubs, all 118 tests reported failing by the caller). All 19 test files were read in full mode, unsharded.
* **Lenses run:** `test-rigor`, `test-fidelity`, `test-maintainability`, `practical-verification`. Each reported `compacted: false`.
* **Pruned:** `eval-rigor`. 🟢 FAST_PASS: No eval files to audit.
* **Zero-Test Guardrail:** passed (`unit` tier declared, 19 test files present, no `eval` tier).
* **Dispatch:** `test-rigor` and `test-fidelity` were requested on `opus` at `medium`; the other two used role defaults. No rejection or substitution was reported.
* **Isolation:** every auditor was told not to open the excluded files, and no report cites them. Their tool logs were not inspected.

**Not verified.** The audit was static and ran no tests. A fixture `.expect(...)` panic would look the same as a stub panic in the Red run. Before locking, `test-fidelity` asks for a check of the Red log that every failure is a `red-phase stub` panic or an assertion on a stubbed constant, not a fixture message such as "the scenario bundle is valid".

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🔴 Blocker | test-fidelity, test-rigor | `wasm_parity.rs:24-25` | Placeholder hashes make the locked parity test impossible to pass |
| TEST-002 | 🟡 Major | test-rigor | `common_checks.rs:161-195` | Hidden-force bombing case is rejected on range first |
| TEST-003 | 🟡 Major | test-fidelity | `air_missions.rs:108-110` | Escort fixture holds a mission its own range forbids |
| TEST-004 | 🟡 Major | test-rigor | `facility_reconciliation.rs:66-152` | No test shows evacuees choose the nearest base |
| TEST-005 | 🟡 Major | test-rigor | `ground_attack_support.rs:106-191` | Ground support untested for interception, grounded CAS, distant fleets |
| TEST-006 | 🟡 Major | test-rigor, test-maintainability | `turn_resets.rs:81-104` | Inactive-nation exclusion is tested only after missions are erased |
| TEST-007 | 🟡 Major | test-rigor | `common/forces.rs:150-167` | Attachment owner filter, hex filter and totals are untested |
| TEST-008 | 🟡 Major | test-rigor | `naval_combat.rs:86-106`, `:340-351` | Four experience multipliers and all wing refit stats are unpinned |
| TEST-009 | 🟡 Major | test-rigor | `task_force_movement.rs:169-262`, `air_missions.rs:373-433` | Several contact and mission-order branches have no test |
| TEST-010 | 🟡 Major | test-rigor | `convoy_operations.rs:125-237` | Escort strength formula and escort eligibility are half tested |
| TEST-011 | 🟡 Major | test-rigor | `amphibious_operations.rs:232-264` | Nothing checks that an undefended landing leaves support unused |
| TEST-012 | 🟡 Major | test-rigor | `common_checks.rs:225-233` | Victory clean-up test passes even if the functions do nothing |
| TEST-013 | 🟡 Major | test-rigor | `naval_validation.rs:39-351` | Three validator rules have no isolating negative test |
| TEST-014 | 🟡 Major | practical-verification | BuildPlan, `wasm_parity.rs:129-134` | Build plan never says the wasm32 parity test will run |
| TEST-015 | 🟡 Major | test-maintainability | `landing_and_air_validation.rs:24-400` | One file does two unrelated jobs |
| TEST-016 | 🟡 Major | test-maintainability | `common_checks.rs:197-263` | Common validation file also tests the engine entry points |
| TEST-017 | 🟡 Major | test-maintainability | `amphibious_operations.rs:22-28` | Landing-force fixture is copied across files |
| TEST-018 | 🟡 Major | test-maintainability | `task_force_movement.rs:171-177` | Same fleet setups are written out repeatedly |
| TEST-019 | 🟡 Major | test-maintainability | `facility_reconciliation.rs:161-210` | Assertion blocks are copied between tests |
| TEST-020 | 🟢 Nit | test-fidelity | `wasm_parity.rs:115-121` | Parity scenario expires Germany's missions at the UK turn start |
| TEST-021 | 🟢 Nit | test-rigor, test-fidelity | Module docs, six files | Module doc comments name the wrong goals |
| TEST-022 | 🟢 Nit | practical-verification | BuildPlan | Plan omits two upstream-preservation checks |
| TEST-023 | 🟢 Nit | practical-verification | BuildPlan, `common/session.rs:29-54` | Trial script needs per-side logs to detect leaks |
| TEST-024 | 🟢 Nit | test-maintainability | `common/session.rs:81-89` | Rejected-without-mutation check exists twice |
| TEST-025 | 🟢 Nit | test-maintainability | `common/forces.rs:251-321` | Placement module also holds state readers and an assertion |
| TEST-026 | 🟢 Nit | test-maintainability | `common/forces.rs:68-69`, `:187-194` | Two names do not say what they mean |
| TEST-027 | 🟢 Nit | test-maintainability | `common_checks.rs:127-128` | Landing cases are selected by label text |
| TEST-028 | 🟢 Nit | test-maintainability | `convoy_operations.rs:123-173` | Two convoy tests check more than one behavior |

## Blockers

### [🔴 Blocker] TEST-001: Placeholder parity hashes mean no implementation can pass the locked test
* **Location**: `crates/naval_and_air_ops/tests/wasm_parity.rs:24-25, 129-134` (`RECORDED_HASHES`, `scenario_hashes_match_the_native_recording`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity` (Blocker), `sdd-egm-code-auditor-test-rigor` (Nit, same constant)
* **Verbatim Evidence**:
  ```rust
  /// `WorldStateHash` after each step of [`play_scenario`], recorded from the native build.
  const RECORDED_HASHES: [&str; 11] = ["not recorded yet"; 11];
  ...
      assert_eq!(play_scenario().hashes, RECORDED_HASHES);
  ```
* **What's Wrong**:
  1. A state hash can never equal `"not recorded yet"`, so a fully compliant crate fails natively and on wasm. It can pass only if the test file is edited during Green, when tests are write-locked. The doc comment also says the values were recorded from the native build, which is not yet true.
  2. Only state hashes are recorded. INV-1 also requires identical events and reports, and outcomes are compared only between two runs on the same target.
  3. Context: the build plan already schedules recording after Green, and `test-rigor` treats the placeholder as expected before Green. Neither says how the locked file receives that one edit.
* **How to Fix**:
  1. Settle the recording step before the lock, in one of two ways. Either name one narrow exemption in the lock manifest (only the `RECORDED_HASHES` literal is filled from the native run after all other tests pass), or move the values to a fixture file outside the lock with the same one-time step. The wasm run must then match unedited. Say in the doc comment that the values are pending, and do not weaken or skip the assertion.
  2. Record a digest of each outcome next to each state hash.
  3. Fix TEST-020 before recording, because it changes the hashes. TEST-014 covers running the wasm32 test afterwards.

## Majors

### [🟡 Major] TEST-002: The bombing case of the hidden-force test is masked by the range check
* **Location**: `crates/naval_and_air_ops/tests/common_checks.rs:161-195` (`hidden_forces_do_not_change_any_validation_result`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  actions.push(("bombing", air_mission("uk_wing", bombing, GERMAN_BEACH, 0)));
  for (label, action) in actions {
      let without_hidden_forces = validate(&visible_world, &action);
      let with_hidden_forces = validate(&hidden_world, &action);
  ```
* **Coverage Gap**:
  1. `uk_wing` is a fighter in London with range 26, and `GERMAN_BEACH` is 27 hexes away. Both worlds return `InvalidTarget` before any later rule runs, so the hidden interceptor never matters and a validator that leaks it (INV-2) passes.
  2. The test compares the two results without pinning either. The `disband`, `disembark` and `assault` cases also compare two rejections.
* **Recommended Tests**:
  1. Base the bombing wing in Dover, 25 hexes away.
  2. For the actions that should be legal (`sail`, `attack`, `landing`, `bombing`), assert that both results equal `Ok(())`.

### [🟡 Major] TEST-003: The escort fixture holds a mission its own range forbids
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:108-110` (`bombing_runs_interception_then_anti_aircraft_fire_then_effect`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-fidelity`
* **Verbatim Evidence**:
  ```rust
  let escort = ("fighter_1", "fighter", "uk", LONDON);
  let cover = ActiveAirDirectiveKind::AirSuperiority;
  place_wing_on_mission(&mut world, escort, cover, (GERMAN_BEACH, 1));
  ```
* **What's Wrong**:
  1. London to `GERMAN_BEACH` is 27 hexes and the fighter's range is 26. §2.3.2 rejects this order, and `landing_and_air_validation.rs:299` asserts that rejection.
  2. The fixture works only because `set_air_wing_directive` does not check range. The main mission-order test starts from a state no legal play can reach, and an executor that ignored out-of-range cover would fail it.
* **How to Fix**:
  1. Station `fighter_1` in Dover (25 hexes). No expected value changes.

### [🟡 Major] TEST-004: No test shows that evacuees choose the nearest base
* **Location**: `crates/naval_and_air_ops/tests/facility_reconciliation.rs:66-103, 127-152` (`ship_escapes_to_the_nearest_port_with_damage`, `wings_escape_within_their_range_or_are_destroyed`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  // Danzig by (26, 2), (26, 1), (27, 0) and Emden by (26, 3), (26, 4), (26, 5) are both three
  // sea hexes away, so the lower HexId wins.
  assert_eq!(berth(&world, "z_1"), (hex(DANZIG), 8_000));
  ```
* **Coverage Gap**:
  1. Every choice between two candidates is an exact tie, and other ship cases leave one friendly port. Code that ignores distance and takes the lowest `HexId` in reach passes, breaking the main rule of §2.9 (G-7).
  2. The rule that a wing at or below 2,000 bps is destroyed is untested; only ships cover it.
* **Recommended Tests**:
  1. Ship: make Dover (`HexId` 62) German, Danzig UK-owned and keep Emden (`HexId` 177) German. A ship leaving Kiel must reach Emden, not the lower-numbered but farther Dover.
  2. Wing: add the equivalent case, with a farther in-range airfield that has a lower `HexId`.
  3. Wing damage boundary:

     | Input | Expected Result |
     | :--- | :--- |
     | Evacuating wing at 2,000 bps | Destroyed |
     | Evacuating wing at 2,001 bps | Relocated at 1 bps |

### [🟡 Major] TEST-005: Ground-attack support is never tested with interception, a grounded wing or a distant fleet
* **Location**: `crates/naval_and_air_ops/tests/ground_attack_support.rs:106-191` (`support_is_cleared_when_nothing_contributes`, `storm_at_either_hex_stops_bombardment`, `close_air_support_takes_fire_at_each_attack`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("submarines do not bombard", submarine),
  ("coastal guns match the fleet", outgunned),
  ("neutral fleet", neutral),
  ("wing covers another hex", wing_elsewhere),
  ```
* **Coverage Gap**: each of these wrong implementations passes.
  1. CAS skips interception. The only CAS case with an interceptor is a rejected assault, so nothing flies.
  2. CAS flies in a storm or ignores `MudRain`. The storm test uses only a battleship.
  3. Every friendly Task Force on the map bombards, because no test has a non-adjacent one.
  4. A destroyed wing stays in `supporting_air_wings`, although only survivors may contribute.
* **Recommended Tests**:
  1. A joint sortie of two CAS wings against one interceptor with exact losses, one wing weak enough to be destroyed. Assert the exact bonus and contributor set.
  2. CAS storm cases at the airfield and at the target, and a CAS mud case.
  3. A "fleet two hexes away" row in the cleared-support table.

### [🟡 Major] TEST-006: Exclusion of inactive nations is tested only after their missions are erased
* **Location**: `crates/naval_and_air_ops/tests/turn_resets.rs:81-104` (`minor_nation_of_a_capitulated_power_takes_no_part`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor` (Major), `sdd-egm-code-auditor-test-maintainability` (Nit)
* **Verbatim Evidence**:
  ```rust
  capitulate(&mut world, "germany");
  expire_power_missions(&mut world, &slug("germany")).expect("missions expire");
  assert_eq!(has_missions(&world, "finland"), (false, false));
  ```
* **Coverage Gap**:
  1. Every mission is already cleared when convoys and the patrol run, so the "takes no part" assertions pass with no participation check at all. §2.3.1 rule 6 has no direct test for interceptors, air escorts, CAS wings, bombarding fleets, raiders, convoy escorts or patrol wings.
  2. The test also bundles expiry, convoy resolution and an interception sortie.
* **Recommended Tests**:
  1. Add a table-driven test that capitulates each force's own nation while its mission is still set, skips expiry, and asserts no contribution for each force kind.
  2. Keep the expiry behavior in its own test and split the other outcomes out.

### [🟡 Major] TEST-007: Attachment filtering and totals are untested
* **Location**: `crates/naval_and_air_ops/tests/common/forces.rs:150-167` (`place_battery`), used by `air_missions.rs`, `ground_attack_support.rs`, `amphibious_operations.rs`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  .add_fixed_attachment(FixedAttachmentState {
      id: slug("battery"),
      owner_power: slug(owner_power),
      hex: hex(land_hex),
  ```
* **Coverage Gap**:
  1. Anti-aircraft fire (§2.7.2) and the coastal total (§2.6) count only attachments on the target hex that are friendly to its owner. Every test has one German battery on a German hex, so code that ignores the owner or the hex, or uses only the first attachment, passes.
  2. The fixed identifier prevents a test from placing two batteries.
* **Recommended Tests**:
  1. Give the helper an identifier parameter.
  2. Place two German batteries and one UK battery on the target hex, plus a German battery on a neighboring hex. Assert the exact anti-aircraft loss and coastal modifier.

### [🟡 Major] TEST-008: Four experience multipliers and all wing refit stats are not pinned
* **Location**: `crates/naval_and_air_ops/tests/naval_combat.rs:86-106, 340-351` (`hit_points_and_experience_scale_the_exchange`, `refitted_ship_deals_more_damage`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  // Seasoned (4_000 experience) multiplies by 1.1, so the UK ship counts as 6_000 x 1.1.
  set_ship(&mut world, "home_fleet", "frigate", 6_000, 4_000);
  ```
* **Coverage Gap**:
  1. Only `Green` and `Seasoned` are exercised, so wrong values for `Regular`, `Veteran` or `Elite` pass.
  2. No experienced wing ever fights, so an air path that drops the multiplier passes.
  3. Bombers have the `hardware` track but no test refits a wing, so air code using base stats (against §2.3.1 rule 5) passes.
* **Recommended Tests**:
  1. A table-driven exchange over all five levels with exact losses:

     | Input | Expected Result |
     | :--- | :--- |
     | `Green` | 10,000 bps multiplier |
     | `Regular` | 10,500 bps multiplier |
     | `Seasoned` | 11,000 bps multiplier |
     | `Veteran` | 11,500 bps multiplier |
     | `Elite` | 12,000 bps multiplier |

  2. One interception with an experienced wing, and one mission by a refitted bomber with an exact effect.

### [🟡 Major] TEST-009: Contact and mission-order branches stated in the design are missing
* **Location**: `crates/naval_and_air_ops/tests/task_force_movement.rs:169-262` (contact tests); `crates/naval_and_air_ops/tests/air_missions.rs:373-433` (patrol tests)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let order = air_mission("bomber_1", AirDirectiveKind::ReconNavalPatrol, at(20, 2), 1);
  let (after, outcome) = execute(&world_with_bomber(), &order);
  ```
* **Coverage Gap**:
  1. No move meets neutral and hostile Task Forces in the same hex, so code that checks "neutral" first sails in without combat and passes.
  2. No meeting engagement has more than one defending Task Force, so fighting only the first passes.
  3. No patrol faces an active interceptor or is destroyed. The reveal is G-5's one exception to the fixed order, yet revealing before interception, or only after surviving ship fire, both pass.
  4. No Interdiction sortie meets an interceptor.
* **Recommended Tests**:
  1. A hex with one neutral and two hostile Task Forces: assert the halt, exact losses for both hostile fleets and no damage to the neutral one.
  2. A patrol destroyed by interceptors (reveals nothing) and one destroyed by ship fire (sector still revealed).
  3. An intercepted Interdiction sortie with an exact effect.

### [🟡 Major] TEST-010: Escort strength and escort eligibility are only half tested
* **Location**: `crates/naval_and_air_ops/tests/convoy_operations.rs:125-160, 210-237` (`raider_and_escort_fight_before_interdiction_is_computed`, `raiders_out_of_place_do_not_count`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  // R = 40 x hp, E = max(20, 30) x hp, interdiction = 100 x R^2 / ((R + E) x 10_000).
  let raid_strength = 40 * u64::from(raider.hp_bps);
  let escort_strength = 30 * u64::from(escort.hp_bps);
  ```
* **Coverage Gap**:
  1. Every escort is a destroyer with `asw` 30 above `surface_attack` 20, so replacing `max(surface_attack, asw)` with `asw` passes.
  2. Only raiders are tested out of position, so an escort outside the route's zones, or a storm-grounded escorting patrol wing, could still count.
* **Recommended Tests**:
  1. A battleship escort (surface 60, `asw` 0) with exact interdiction.
  2. Out-of-zone and grounded escort cases that leave the raid at its unescorted 4,000.

### [🟡 Major] TEST-011: Nothing checks that an undefended landing leaves support unused
* **Location**: `crates/naval_and_air_ops/tests/amphibious_operations.rs:232-264` (`undefended_coast_is_captured_without_combat`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(outcome.events.len(), 1, "{label}: one HexCaptured event");
  assert!(outcome.combat_reports.is_empty(), "{label}");
  ```
* **Coverage Gap**:
  1. §2.6 resolves support only when a hostile unit is on the target. This world has no CAS wing or battery, so code that always flies support passes, although in play it would cost wings strength for nothing.
  2. The event is only counted, so a wrong event kind or attribution passes.
* **Recommended Tests**:
  1. Add a CAS wing covering the beach and a battery with an anti-aircraft rating. Assert the wing keeps 10,000 bps and there is no report.
  2. Compare the event with the exact expected `HexCaptured` value.

### [🟡 Major] TEST-012: The victory clean-up test accepts functions that do nothing
* **Location**: `crates/naval_and_air_ops/tests/common_checks.rs:225-233` (`victory_leaves_clean_up_functions_open`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  clear_ground_attack_support(&mut world);
  expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
  expire_air_interdiction(&mut world, PlayableSide::Axis).expect("interdiction expires");
  ```
* **Coverage Gap**:
  1. The world has no support, missions, interdiction or stranded forces, and only `Ok` is checked. Functions that return early once a victor is set pass, although §2.2.2 says they still work.
* **Recommended Tests**:
  1. Before setting the victor, seed combat support, a UK mission, interdiction on UK land and a German ship in a captured Kiel. Assert that each is cleared or relocated.

### [🟡 Major] TEST-013: Three validator rules have no isolating negative test
* **Location**: `crates/naval_and_air_ops/tests/naval_validation.rs:39-129, 168-212, 297-351`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "no fuel",
  |world| set_fuel(world, "uk", 0),
  sail("squadron", &[at(4, 2)]),
  InsufficientResources,
  ```
* **Coverage Gap**:
  1. Whole-path fuel: the only fuel rejection is a one-step path with 0 fuel, so pricing just the first step passes.
  2. No sea zone: `SetConvoyMission` must return `InvalidTerrain` there, but every fixture sea hex has a zone.
  3. Off-map port: `AssembleTaskForce` is tested with an off-map `sea_hex` but not an off-map `port_hex`.
* **Recommended Tests**:
  1. Fuel boundary on a three-step path costing 2:

     | Input | Expected Result |
     | :--- | :--- |
     | 1 fuel | `InsufficientResources` |
     | 2 fuel | Accepted |

  2. An off-map assembly port, and a convoy mission from a hex with no sea zone. If the scenario schema makes the latter impossible, note that in the design.

### [🟡 Major] TEST-014: The build plan never says the wasm32 parity test will be run
* **Location**: BuildPlan (verification paragraph); `crates/naval_and_air_ops/tests/wasm_parity.rs:129-134` (`scenario_hashes_match_the_native_recording`)
* **Auditor(s)**: `sdd-egm-code-auditor-practical-verification`
* **Verbatim Evidence**:
  ```text
  BuildPlan: "wasm32 parity hashes are recorded from the native run after Green."
  design.md 4.3.1: "`cargo test --target wasm32-unknown-unknown -p naval_and_air_ops` compares a multi-turn naval and air scenario with recorded native hashes."
  ```
* **What's Wrong**:
  1. The only wasm32 steps the plan names are recording hashes natively and running clippy. Recording and passing natively compares the native build with itself, and clippy executes nothing, so G-9 and INV-1 could be reported covered without wasm32 ever running the scenario.
* **How to Fix**:
  1. After recording, run `cargo test --target wasm32-unknown-unknown -p naval_and_air_ops` and confirm both `wasm_parity` tests actually ran (not "0 tests").
  2. If the wasm test runner is unavailable, report G-9 as pending.

### [🟡 Major] TEST-015: `landing_and_air_validation.rs` does two jobs
* **Location**: `crates/naval_and_air_ops/tests/landing_and_air_validation.rs:24-400`
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  //! Accept and reject rules of the landing and air actions (design section 2.3.2; G-3, G-4,
  //! INV-3, INV-5).
  ```
* **What's Wrong**:
  1. Lines 46-237 test embark, disembark and assault with `world_with_landing_force`. Lines 239-400 test rebase and air missions with `world_with_wings`. The suites share no fixture, against "one job per file".
* **How to Fix**:
  1. Split into `landing_validation.rs` and `air_validation.rs`, each with its fixture and a module doc naming its goals and invariants.

### [🟡 Major] TEST-016: `common_checks.rs` also tests the engine entry points
* **Location**: `crates/naval_and_air_ops/tests/common_checks.rs:197-263` (`assert_precondition_failure` and the four tests after it)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  /// Checks the entry points that a declared victor closes.
  #[test]
  fn victory_closes_actions_support_and_convoys() {
  ```
* **What's Wrong**:
  1. Lines 84-195 check validator rules common to all actions. Lines 197-263 check guards on the engine functions, with their own helper and imports.
* **How to Fix**:
  1. Move lines 197-263 into `engine_preconditions.rs` with a module doc.

### [🟡 Major] TEST-017: The landing-force fixture is copied across files
* **Location**: `crates/naval_and_air_ops/tests/amphibious_operations.rs:22-28`; `crates/naval_and_air_ops/tests/landing_and_air_validation.rs:24-36` (`world_with_landing_force`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  fn world_with_landing_force(ships: &[(&str, &str)]) -> WorldState {
      let mut world = uk_turn();
      place_task_force(&mut world, "landing_force", "uk", at(26, 3), ships);
      place_embarked_unit(&mut world, "marines", "uk", "landing_force");
  ```
* **What's Wrong**:
  1. Two same-named helpers differ only in which value is a parameter. The setup is also written inline at `amphibious_operations.rs:80-86, 107-115, 238-245, 270-278`, `common_checks.rs:269-276` and `wasm_parity.rs:56-63`.
* **How to Fix**:
  1. Add `place_landing_force(world, sea_hex, ships)` to `common/forces.rs` and use it where it fits.

### [🟡 Major] TEST-018: The same fleet setups are written out again and again
* **Location**: `crates/naval_and_air_ops/tests/task_force_movement.rs:171-177` and the sites below
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
      place_task_force(
          &mut world,
          "americans",
          "usa",
          at(6, 2),
  ```
* **What's Wrong**:
  1. Neutral US destroyer: `task_force_movement.rs:171-177, 188-194`, `naval_combat.rs:173-179, 194-200`, `air_missions.rs:421-427`.
  2. German destroyer: `task_force_movement.rs:220-226, 251-257, 268-274`.
  3. German submarine: `naval_combat.rs:52-58`, `naval_validation.rs:358-364`, `convoy_operations.rs:86-92, 252-258`.
* **How to Fix**:
  1. Add `place_neutral_destroyer`, `place_german_destroyer` and `place_german_submarine` (each taking `world` and `sea_hex`) to `common/forces.rs`.

### [🟡 Major] TEST-019: Assertion blocks are copied between tests
* **Location**: `crates/naval_and_air_ops/tests/facility_reconciliation.rs:161-166, 189-194, 205-210`; `crates/naval_and_air_ops/tests/task_force_movement.rs:74-85, 233-243`
* **Auditor(s)**: `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
      let hash_before = world.compute_hash();
      assert_eq!(
          reconcile(&mut world, KIEL, "uk"),
          NavalAirOutcome::default()
      );
  ```
* **What's Wrong**:
  1. The "call does nothing" check appears three times in `facility_reconciliation.rs`.
  2. Two tests in `task_force_movement.rs` repeat the whole even destroyer exchange.
* **How to Fix**:
  1. Add `assert_reconcile_changes_nothing(world, facility, owner)` in the first file.
  2. Add `assert_even_exchange(before, after, defender, attacker)` in the second, each with a one-line doc.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-020 | `wasm_parity.rs:115-121` | The scenario expires Germany's missions at the start of the UK turn, unlike the §2.2.3 call contract. | Pass `slug("uk")` before the hashes are recorded. |
| TEST-021 | Module docs of `air_missions.rs`, `amphibious_operations.rs`, `naval_combat.rs`, `task_force_movement.rs`, `landing_and_air_validation.rs`, `naval_validation.rs` | The goal numbers do not match §1.3, mostly one too low. | Use G-5 air, G-4 amphibious, G-3 naval combat, G-2 movement; G-1, G-4, G-5 landing and air validation; G-1, G-2, G-3, G-6 naval validation. |
| TEST-022 | BuildPlan (INV-9 linter tier) | The plan omits the workspace-wide `cargo test` and the `packages/` diff listed in §4.3.1. | Add both to the INV-9 step. |
| TEST-023 | BuildPlan (practical trial), `common/session.rs:29-54` | A trial script reusing the test driver's unfiltered outcome would not detect hidden-force leaks. | Read each side's log and reports through `FowSession`, follow the §2.2.3 order over a round boundary, wrap one `AttackHex` in support and clear, and treat the first raider's hex in a convoy report as intended disclosure. |
| TEST-024 | `common/session.rs:81-89`, `common_checks.rs:197-207` | `assert_rejected` and `assert_precondition_failure` repeat the same error and unchanged-hash check. | Move `assert_precondition_failure` into `common/session.rs` and call it from `assert_rejected`. |
| TEST-025 | `common/forces.rs:251-321` | A module documented as placement and state changes also holds read accessors and `only_report`. | Move them to `common/inspect.rs` or widen the module doc. |
| TEST-026 | `common/forces.rs:68-69, 187-194` | The parameter `at` shadows the coordinate constructor's name, and `set_ship` does not say what it sets. | Rename to `airfield` and `set_ship_hp_and_experience`. |
| TEST-027 | `common_checks.rs:127-128` | Landing cases are filtered by label strings, so a renamed label silently drops its case. | List the three actions directly or through a `landing_actions(owner)` helper. |
| TEST-028 | `convoy_operations.rs:123-160, 162-173` | Two convoy tests each bundle separate outcomes (the `turn_resets.rs` case is in TEST-006). | Split by outcome, sharing the existing fixtures. |

---

# Test Audit Report: `naval_and_air_ops`, Iteration 2

## Audit Summary

**Verdict: APPROVED** with 0 Blockers, 15 Majors and 3 Nits. All paths are relative to the repository root.

All 28 iteration 1 findings are resolved, and the rejected sub-case of TEST-013 is honored. The 15 Majors are coverage gaps that iteration 1 did not report. Each describes a design rule that a wrong implementation could break while the hand-written assertions still pass. The parity recording cannot catch this, because it is taken from the implementation itself. The verdict does not require another round. Any Major that is accepted needs to go in before the tests are locked for Green. No two auditors made opposing demands, and no finding needs a design clarification.

* **Origin of active findings:** 1 is in the delta (TEST-045, Nit). The other 17 are `[EARLIER-ROUND MISS]` (15 Majors, 2 Nits). There are no pre-existing items.
* **Audited:** test revision `c60ed83`, pre-Green (compile-only stubs, all 140 tests reported failing by the caller). 17 active test files, unsharded: 14 in full mode and 3 in delta mode (`naval_combat.rs`, `naval_validation.rs`, `turn_resets.rs`).
* **Carried forward:** 🟢 FAST_PASS (Carryover): `common/actions.rs`, `common/exchange.rs`, `common/mod.rs`, `common/scenario.rs` and `public_surface.rs` are unchanged.
* **Lenses run:** `test-rigor` (15 Majors, 1 Nit), `test-fidelity` (PASS), `test-maintainability` (1 Nit), `practical-verification` (1 Nit, run because the build plan changed). Each reported `compacted: false`.
* **Pruned:** `eval-rigor`. 🟢 FAST_PASS: No eval files to audit.
* **Zero-Test Guardrail:** passed (`unit` tier declared, 22 test files present, no `eval` tier).
* **Dispatch:** `test-rigor` and `test-fidelity` were requested on `opus` at `medium`; the other two used role defaults. No rejection or substitution was reported.
* **Isolation:** every auditor was told not to open the excluded files, and no report cites them. Their tool logs were not inspected.

**Not verified.**

* The audit was static and ran no tests. Stubs panic at the first call into the crate, so later assertions have never run.
* Line numbers and snippets are as the auditors reported them. The synthesizer did not re-read the test files.
* `successive_engagements_use_different_draws` compares two seeded losses whose draws were not computed. If that assertion alone fails after Green, check the seed before the implementation.
* `parity/recorded_native_outcomes.txt` still says `pending` on all 11 lines. It has to be recorded from the native run before the wasm32 run.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-029 | 🟡 Major | test-rigor | `air_missions.rs:35-39`, `ground_attack_support.rs:24-27` | No test shows a sector covering a hex off its centre |
| TEST-030 | 🟡 Major | test-rigor | `air_missions.rs:380-393` | Interdiction anti-aircraft fire and its combat report are untested |
| TEST-031 | 🟡 Major | test-rigor | `air_missions.rs:447-455`, `ground_attack_support.rs:159-175` | Mud at both hexes and interception in mud are untested |
| TEST-032 | 🟡 Major | test-rigor | `air_missions.rs:286-329`, `ground_attack_support.rs:108-138` | Air escort and CAS wing eligibility is only partly tested |
| TEST-033 | 🟡 Major | test-rigor | `landing_validation.rs:160-165` | No assault is validated against a visible enemy defender |
| TEST-034 | 🟡 Major | test-rigor | `air_missions.rs:110-125`, `convoy_operations.rs:108-121` | Stand-down and clear tests cannot detect a spent force |
| TEST-035 | 🟡 Major | test-rigor | `air_missions.rs`, `task_force_movement.rs`, `convoy_operations.rs` | Acting force never dies in superiority, meeting or convoy fights |
| TEST-036 | 🟡 Major | test-rigor | `common_checks.rs:153-157` | Minor-nation orders are validated but never executed |
| TEST-037 | 🟡 Major | test-rigor | `landing_validation.rs:59-109` | Disembarking onto neutral or allied coasts is untested |
| TEST-038 | 🟡 Major | test-rigor | `facility_reconciliation.rs:206-216` | Reconciliation rule order is not tested |
| TEST-039 | 🟡 Major | test-rigor | `convoy_operations.rs:259-289` | No test excludes a patrol wing outside the route's zones |
| TEST-040 | 🟡 Major | test-rigor | `common/forces.rs:337-339` | Fuel payment is not shown to preserve other stockpile fields |
| TEST-041 | 🟡 Major | test-rigor | `turn_resets.rs:83-101` | Mission expiry is untested for a capitulated minor nation |
| TEST-042 | 🟡 Major | test-rigor | `naval_combat.rs:105-117` | The armor and defense floor of 1 is untested |
| TEST-043 | 🟡 Major | test-rigor | `ground_attack_support.rs:30-33` | Only battleships are shown to bombard |
| TEST-044 | 🟢 Nit | test-rigor | Three test files | Three smaller reveal, blocking and experience checks are missing |
| TEST-045 | 🟢 Nit | test-maintainability | `ground_attack_support.rs:185-187` and others | Force-placement setups are rewritten across test files |
| TEST-046 | 🟢 Nit | practical-verification | BuildPlan | Practical trial never says it captures a facility |

## Blockers

None.

## Majors

### [🟡 Major] TEST-029: [EARLIER-ROUND MISS] No test shows a standing mission covering a hex off its centre
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:35-39` (`place_interceptor`); `crates/naval_and_air_ops/tests/ground_attack_support.rs:24-27` (`place_support_wing`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let cover = ActiveAirDirectiveKind::AirSuperiority;
  place_wing_on_mission(world, fighter, cover, (GERMAN_BEACH, 1));
  ```
* **Coverage Gap**:
  1. Every interceptor, escort and CAS wing that takes part is centred exactly on the attacked hex. The only off-centre cases are negative (`EMDEN`).
  2. Code that tests `directive.target_hex == target_hex` and ignores `radius_hexes` passes, although §2.1 defines a sector as every hex within the radius.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Interceptor centred on `KIEL`, radius 1, raid on `GERMAN_BEACH` | It fights |
  | Same interceptor, radius 0 | It takes no part |
  | CAS wing centred one hex from the target, radius 1 | Attack bonus 4_000 |
  | Same wing, radius 0 | No support |

### [🟡 Major] TEST-030: [EARLIER-ROUND MISS] Anti-aircraft fire on Interdiction, and its report, are untested
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:380-393` (`intercepted_interdiction_is_weaker`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  place_interceptor(&mut world);
  let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 1);
  let (after, _) = execute(&world, &order);
  ```
* **Coverage Gap**:
  1. §2.7.2 step 3 applies ground fire to CAS, Interdiction and Strategic Bombing. Batteries appear only in the bombing and CAS tests, so skipping step 3 for Interdiction passes.
  2. The test discards the outcome, so a missing report or the wrong domain passes. §2.3.4 requires `Air` at the target hex.
* **Recommended Tests**:
  1. Add a battery case for Interdiction. Assert the exact remaining strength, the reduced interdiction and `only_report(.., CombatDomain::Air, GERMAN_BEACH)`.

### [🟡 Major] TEST-031: [EARLIER-ROUND MISS] Mud at both hexes, and interception in mud, are untested
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:447-455` (`strength_and_mud_reduce_the_effect`); `crates/naval_and_air_ops/tests/ground_attack_support.rs:159-175`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  set_weather(&mut world, "west", WeatherState::MudRain);
  let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 0);
  ```
* **Coverage Gap**:
  1. Mud is only ever set at one of the two hexes, so multiplying both factors (0.36) instead of using the worse one (0.6) passes.
  2. No muddy sortie meets an interceptor, so scaling `air_attack` by weather passes, although §2.7.2 step 1 excludes interception.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | `west` and `east` both in `MudRain`, full-strength bomber on Interdiction | 24 interdiction |
  | Muddy intercepted sortie | `jagd_1` loses exactly `exchange(10, 30)` |

### [🟡 Major] TEST-032: [EARLIER-ROUND MISS] Eligibility of air escorts and CAS wings is only partly tested
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:286-309, 313-329` (`distant_or_grounded_interceptors_do_not_fight`, `neutral_fighters_do_not_intercept`); `crates/naval_and_air_ops/tests/ground_attack_support.rs:108-138` (`support_is_cleared_when_nothing_contributes`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("neutral fleet", neutral),
  ("fleet two hexes away", distant),
  ("wing covers another hex", wing_elsewhere),
  ```
* **Coverage Gap**:
  1. The sector, storm and neutrality rules are tested for interceptors but not for escorts. An escort that is out of sector, grounded or owned by the pre-war USA could join and pass.
  2. CAS wings are only ever UK or capitulated Canadian. Accepting a pre-war USA wing (an INV-5 breach) passes, and so does ignoring a USA wing at war.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Distant escort | Bomber loss stays `exchange(30, 20)` |
  | Escort whose own airfield is in a storm | Bomber loss stays `exchange(30, 20)` |
  | Pre-war USA escort | Bomber loss stays `exchange(30, 20)` |
  | USA CAS wing before `usa_enters_war` | No support |
  | USA CAS wing after `usa_enters_war` | Attack bonus 4_000 |

### [🟡 Major] TEST-033: [EARLIER-ROUND MISS] No assault is validated against a visible enemy defender
* **Location**: `crates/naval_and_air_ops/tests/landing_validation.rs:160-165` (`assault_on_a_visible_allied_unit_is_rejected`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  place_unit(&mut world, "americans", "usa", ISLAND);
  let landing = assault("marines", "landing_force", ISLAND);
  assert_eq!(validate(&world, &landing), Err(TargetOccupied));
  ```
* **Coverage Gap**:
  1. §2.3.2 rejects only a visible non-hostile unit. All sensors have range 0 and the beach is outside every UK city, port and airfield ring, so every garrison in the suite is unseen.
  2. A validator that returns `TargetOccupied` for any visible unit passes, yet it would forbid landing on any garrison a player has scouted.
* **Recommended Tests**:
  1. Reveal `GERMAN_BEACH` to the Allies, for example by a patrol in the same session. Assert that the assault on the visible garrison validates as `Ok(())` and executes.

### [🟡 Major] TEST-034: [EARLIER-ROUND MISS] The stand-down test cannot detect a wing being spent
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:110-125` (`standing_down_is_free_and_keeps_readiness`); `crates/naval_and_air_ops/tests/convoy_operations.rs:108-121` (convoy `Clear` test)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  .set_air_wing_directive(&slug("bomber_1"), Some(mission), true)
  ...
  assert_eq!((&bomber.directive, bomber.has_acted), (&None, true));
  ```
* **Coverage Gap**:
  1. The wing starts with `has_acted == true` and is expected to stay `true`. An executor that sets the flag for every directive, `StandDown` included, passes, although §2.7.1 leaves it unchanged.
  2. The convoy `Clear` test has the same blind spot.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | `StandDown` with `has_acted == false` | Stays `false` |
  | `StandDown` with `has_acted == true` | Stays `true` |
  | Convoy `clear` with `has_acted == false` | Stays `false` |
  | Convoy `clear` with `has_acted == true` | Stays `true` |

### [🟡 Major] TEST-035: [EARLIER-ROUND MISS] The acting force is never destroyed in Air Superiority, a meeting engagement or a convoy fight
* **Location**: `crates/naval_and_air_ops/tests/air_missions.rs:333-355` (`air_superiority_fights_once_and_stays_on_station`); `crates/naval_and_air_ops/tests/task_force_movement.rs:209-227`; `crates/naval_and_air_ops/tests/convoy_operations.rs:163-180`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(6, 2)));
  assert_eq!(readiness(&after, "squadron"), (0, true));
  ```
* **Coverage Gap**:
  1. The executor writes a directive or readiness to the acting force after combat. If that force was just destroyed, the write can fail, so hidden contact causes an execution error and breaks G-1 and §2.3.1 rule 3. §2.7.2 stores the directive only if the wing survives.
  2. Only an attacker sunk in a plain `NavalAttack` is exercised, incidentally, in `losses_stay_within_their_limits`. No convoy test shows that a sunk raider adds nothing to `R`.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | 100 bps fighter setting Air Superiority into `jagd_1` | Success, wing removed |
  | 100 bps destroyer sailing into a hidden fleet | Success, Task Force removed |
  | 100 bps destroyer assembling into a hidden fleet | Success, Task Force removed |
  | 100 bps raider meeting an escort | Raider removed, interdiction `Some(0)` |

### [🟡 Major] TEST-036: [EARLIER-ROUND MISS] Minor-nation orders are validated but never executed
* **Location**: `crates/naval_and_air_ops/tests/common_checks.rs:153-157` (`forces_of_a_controlled_minor_nation_accept_orders`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  let order = sail("canada_fleet", &[at(4, 2)]);
  assert_eq!(validate(&world, &order), Ok(()));
  ```
* **Coverage Gap**:
  1. No test executes an action by a Canadian force. An executor that rejects minor-owned forces, or takes fuel from the owner instead of the active power (§2.3.1 rule 4), passes.
  2. No test orders a capitulated minor's force, although "Controlled" requires an active minor nation (§2.1).
* **Recommended Tests**:
  1. Execute the sail. Assert the new hex and the fuel taken from the UK.
  2. Capitulate Canada and assert `NotOwnedByActivePower` with an unchanged hash.

### [🟡 Major] TEST-037: [EARLIER-ROUND MISS] Disembarking onto a neutral or allied coast is untested
* **Location**: `crates/naval_and_air_ops/tests/landing_validation.rs:59-109` (`invalid_disembarkation_is_rejected`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  "hostile coast",
  ...
  "unowned coast",
  ```
* **Coverage Gap**:
  1. The owner rule is checked only for hostile and unowned land. A same-side check would let UK marines land in the pre-war USA (an INV-5 breach). An own-land-only check would refuse a wartime ally's coast. Both pass.
  2. Docking and assembling at an ally's port also have no positive case.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | Disembark onto a pre-war USA coast | `InvalidTarget` |
  | Same landing after `usa_enters_war` | `Ok(())` |
  | Disband or assemble at `NORFOLK` after `usa_enters_war` | Accepted |

### [🟡 Major] TEST-038: [EARLIER-ROUND MISS] The order of the reconciliation rules is not tested
* **Location**: `crates/naval_and_air_ops/tests/facility_reconciliation.rs:206-216` (`forces_of_a_capitulated_power_are_destroyed`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  capitulate(&mut world, "germany");
  let outcome = reconcile(&mut world, KIEL, "uk");
  ```
* **Coverage Gap**:
  1. §2.9 applies the capitulated-owner rule before the friendly-controller rule. The test uses only an owner hostile to the captor, so both orders agree.
  2. Checking friendliness first would keep a capitulated Canadian ship in a UK-held port and pass.
* **Recommended Tests**:
  1. Dock a Canadian ship and station a Canadian wing at UK-held `KIEL`, capitulate Canada and reconcile for the UK. Expect both destroyed in one `allies` event.

### [🟡 Major] TEST-039: [EARLIER-ROUND MISS] No test excludes a patrol wing outside the route's sea zones
* **Location**: `crates/naval_and_air_ops/tests/convoy_operations.rs:259-289` (`forces_out_of_place_do_not_count`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  ("raider off the route", distant_raider, 0),
  ("raiding wing in a storm", grounded_raider, 0),
  ("escort off the route", distant_escort, 4_000),
  ("escorting wing in a storm", grounded_escort, 4_000),
  ```
* **Coverage Gap**:
  1. The zone rule is tested for Task Forces only. `place_patrol` always targets `(8, 2)`, inside `sz_west`.
  2. Counting every patrol wing anywhere on the map passes, although §2.8 step 1 requires the target hex to be in the route's zones.
* **Recommended Tests** (let `place_patrol` take a target):

  | Input | Expected Result |
  | :--- | :--- |
  | Raiding wing targeting `(20, 2)` | Interdiction 0 |
  | Escorting wing targeting `(20, 2)` | Interdiction stays 4_000 |
  | Patrol targeting `(15, 2)` with radius 1 | The target hex decides, not the sector |

### [🟡 Major] TEST-040: [EARLIER-ROUND MISS] Nothing checks that paying fuel preserves the rest of the stockpile
* **Location**: `crates/naval_and_air_ops/tests/common/forces.rs:337-339` (`fuel`), used by every fuel assertion
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  pub fn fuel(world: &WorldState, power: &str) -> i64 {
      world.economy().stockpiles[power].fuel
  }
  ```
* **Coverage Gap**:
  1. §2.3.1 rule 4 leaves every other stockpile field unchanged, but tests read only `fuel`. An executor that writes a fresh stockpile with the right fuel and zero manpower passes.
  2. The fixture's `materials` map is empty, so lost materials would also go unseen.
* **Recommended Tests**:
  1. Seed a non-empty materials entry. After one paid action, compare the UK stockpile with a clone of the original in which only `fuel` is reduced, and check that other powers' stockpiles are unchanged.

### [🟡 Major] TEST-041: [EARLIER-ROUND MISS] Mission expiry is not tested for a capitulated minor nation
* **Location**: `crates/naval_and_air_ops/tests/turn_resets.rs:83-101` (`world_after_german_capitulation`, `capitulation_ends_the_missions_of_minor_nations`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  capitulate(&mut world, "germany");
  expire_power_missions(&mut world, &slug("germany")).expect("missions expire");
  ```
* **Coverage Gap**:
  1. §2.2.2 clears the missions of every minor nation the power controls, "capitulated or not". Only the major power is capitulated here.
  2. Reusing the usual "active minor" filter passes and leaves missions set past their reset point (INV-8).
* **Recommended Tests**:
  1. Give Canada missions, capitulate Canada, expire the UK's missions and assert `has_missions(&world, "canada") == (false, false)`.

### [🟡 Major] TEST-042: [EARLIER-ROUND MISS] The `max(1, armor or defense)` floor is untested
* **Location**: `crates/naval_and_air_ops/tests/naval_combat.rs:105-117` (`losses_stay_within_their_limits`); ship and wing types in `crates/naval_and_air_ops/tests/common/scenario.rs:326-366`
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  // Attack 60 on durability 5 x 150 / 100 = 7.5 would cost about 16_000.
  let strong = world_with_fleets(&[("warspite", "battleship")], &[("tanker", "transport")]);
  ```
* **Coverage Gap**:
  1. §2.3.3 floors armor and defense at 1. Every fixture type has at least 5, so code without the floor passes.
  2. That code would then divide by zero for a target group whose ships or wings all have armor or defense 0.
* **Recommended Tests**:
  1. Add an unarmored ship type and attack it with a weak ship, so the loss stays below the 8_000 limit. Assert the loss computed with armor 1.

### [🟡 Major] TEST-043: [EARLIER-ROUND MISS] Only battleships are shown to bombard
* **Location**: `crates/naval_and_air_ops/tests/ground_attack_support.rs:30-33` (`place_battleship`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  place_task_force(world, task_force, owner, sea_hex, &[(&ship, "battleship")]);
  ```
* **Coverage Gap**:
  1. §2.7.4 lets `Surface`, `Capital` and `Carrier` ships bombard. All positive cases use a battleship and the only negative one is a submarine.
  2. Code that counts `Capital` alone passes.
* **Recommended Tests**:

  | Input | Expected Result |
  | :--- | :--- |
  | One Task Force of a destroyer (20), a carrier (40) and a submarine | Attack bonus 3_000, which is (20 + 40) x 50 |

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-044 | `task_force_movement.rs:92`; `facility_reconciliation.rs:76-100`; `air_missions.rs:467-487` | `[EARLIER-ROUND MISS]` Not asserted: the Axis reveal after a hostile assembly, escape past a hostile fleet (§2.9), and the patrol wing's 250 experience after ship fire. | Assert `revealed_hexes(&after, "axis")`, put a UK fleet across the route to Danzig, and assert the bomber's experience in the patrol strike test. |
| TEST-045 | `ground_attack_support.rs:24-27, 185-187`; `wasm_parity.rs:90-92`; `amphibious_operations.rs:201-203, 262-264`; `common_checks.rs:209-211`; `engine_preconditions.rs:54-56`; `inactive_nations.rs:23-33` | German interceptor, beach CAS bomber and one-ship convoy setups repeat `place_interceptor`, `place_support_wing`, `place_raider` or `place_escort`. The auditor rates this borderline. | Move `place_interceptor`, a beach CAS helper and one convoy-force helper into `common/forces.rs`. |
| TEST-046 | BuildPlan (practical trial) | `[EARLIER-ROUND MISS]` The trial does not say it captures a port or airfield holding ships or wings, so the filtered `FacilityReconciled` view (§2.9) may go unseen. This narrows TEST-023. | Add one step: capture such a facility, reconcile in the same session closure, and read both sides' filtered logs. |

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | Expected values sit outside the test lock; a pending file fails (rigor, fidelity). |
| TEST-002 | RESOLVED | Bomber is based in Dover, within range (fidelity, rigor). |
| TEST-003 | RESOLVED | Escort is based in Dover, within range (fidelity, rigor). |
| TEST-004 | RESOLVED | Nearest-base, tie and limit cases present (rigor). |
| TEST-005 | RESOLVED | Interception and storm cases present (rigor). Further gaps are in TEST-032. |
| TEST-006 | RESOLVED | `inactive_nations.rs` tests exclusion with missions still set (rigor, fidelity). |
| TEST-007 | RESOLVED | Mixed batteries are placed (rigor). |
| TEST-008 | RESOLVED | Closed by rigor; fidelity confirmed experience thresholds and totals. |
| TEST-009 | RESOLVED | Closed by rigor. |
| TEST-010 | RESOLVED | Closed by rigor. The patrol-wing zone case is new (TEST-039). |
| TEST-011 | RESOLVED | Closed by rigor. |
| TEST-012 | RESOLVED | Clean-up starts from non-empty state (fidelity, rigor). |
| TEST-013 | RESOLVED; HONORED (REJECTED) | Off-map port and fuel boundary added; the no-sea-zone case stays rejected (rigor, fidelity). |
| TEST-014 | RESOLVED | Plan runs wasm32 parity, else reports G-9 pending (practical-verification). |
| TEST-015 | RESOLVED | File split in two (maintainability). |
| TEST-016 | RESOLVED | Entry-point tests moved to `engine_preconditions.rs` (maintainability). |
| TEST-017 | RESOLVED | Closed by maintainability. |
| TEST-018 | RESOLVED | Shared fleet helpers replace repeats (maintainability). |
| TEST-019 | RESOLVED | Assertion helpers replace copied blocks (maintainability). |
| TEST-020 | RESOLVED | UK turn start expires only UK missions (fidelity, rigor). |
| TEST-021 | RESOLVED | Closed by maintainability. |
| TEST-022 | RESOLVED | Plan includes workspace tests and `packages/` diff (practical-verification). |
| TEST-023 | RESOLVED | Plan reads each side's filtered output (practical-verification). See TEST-046. |
| TEST-024 | RESOLVED | One shared precondition assertion (maintainability, fidelity). |
| TEST-025 | RESOLVED | Module doc now covers readers (maintainability). |
| TEST-026 | RESOLVED | Closed by maintainability. |
| TEST-027 | RESOLVED | Cases come from `landing_actions` (maintainability). |
| TEST-028 | RESOLVED | Tests split by outcome (maintainability, rigor). |

---

# Test Audit Report: `naval_and_air_ops`, Iteration 3

## Audit Summary

**Verdict: APPROVED** with 0 Blockers, 3 Majors and 4 Nits. All paths are relative to the repository root.

The verdict does not require another round. TEST-047 to TEST-049 each let a wrong production repair pass the suite, so any that is accepted should go in before the repair is made. No two auditors made opposing demands, and no finding needs a design clarification.

* **Origin of active findings:** all 7 are in the delta. None is `[EARLIER-ROUND MISS]` or pre-existing.
* **Audited:** test revision `41ad4dc`, after the cut-local amendment to design sections 2.3.2 and 2.6 (G-1, INV-2). 5 active test files, unsharded: `landing_on_inactive_forces.rs` in full mode; `ground_attack_support.rs`, `naval_combat.rs`, `naval_validation.rs` and `task_force_movement.rs` in delta mode.
* **Carried forward:** 🟢 FAST_PASS (Carryover): the other 19 test files are unchanged. No open finding is carried forward, since the prior contexts record every earlier finding as accepted, apart from the rejected sub-case of TEST-013.
* **Lenses run:** `test-rigor` (3 Majors, 1 Nit), `test-maintainability` (1 Major, 3 Nits), `test-fidelity` (1 Nit), `practical-verification` (PASS, run because the design was amended). Each reported `compacted: false`. TEST-049 and TEST-051 each merge two auditors' findings.
* **Pruned:** `eval-rigor`. 🟢 FAST_PASS: No eval files to audit.
* **Zero-Test Guardrail:** passed (`unit` tier declared, 24 test files present, no `eval` tier).
* **Dispatch:** `test-rigor` and `test-fidelity` were requested on `opus` at `medium`; the other two used role defaults. No rejection or substitution was reported.
* **Isolation:** every auditor was told not to open the excluded files, and no report cites them. Their tool logs were not inspected.

**Notes for the production repair** (from reading the code, not from a test run).

* The 5 red tests are the four in `landing_on_inactive_forces.rs` and `move_halted_beside_a_neutral_fleet_reports_combat_and_neutral_contact`.
* The fifth is outside the G-1 and INV-2 amendment. `test-fidelity` traces it to `move_task_force` (`src/task_force_actions.rs`), which returns from the hostile-contact path without the neutral-contact event. A repair limited to the landing rules would leave it red.
* `test-rigor` traces both capitulated-nation tests to `WorldFacts::seen_ground_unit_owner_at` (`src/facts_world.rs`), which reports a unit that the view does not list, so the direct call refuses an action the validator accepted.

**Not verified.**

* The audit was static and ran no tests. The suite state (164 pass, 5 fail by intent) is as the caller reported it.
* Line numbers and snippets are as the auditors reported them. The synthesizer did not re-read the test files.
* Most repairs made for iteration 2 have not been re-checked by any test audit round. See the note under Prior-Finding Closure.

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-047 | 🟡 Major | test-rigor | `landing_on_inactive_forces.rs:67-89` | No test fights a minor nation's unit whose controller stays active |
| TEST-048 | 🟡 Major | test-rigor | `landing_on_inactive_forces.rs:19-26, 58-65` | Stopped landings never show that air support stays unused |
| TEST-049 | 🟡 Major | test-rigor, test-maintainability | `task_force_movement.rs:284-305` | Halt test misses the hex reveal and copies the event block |
| TEST-050 | 🟢 Nit | test-rigor | `landing_on_inactive_forces.rs:94-100` | Reveal assertion is already true before the capitulated-nation assault |
| TEST-051 | 🟢 Nit | test-fidelity, test-maintainability | `naval_combat.rs:314-324` | Partial-sinking test pins list order and repeats an extraction |
| TEST-052 | 🟢 Nit | test-maintainability | `naval_combat.rs:1-2` | Module doc comment omits INV-4 |
| TEST-053 | 🟢 Nit | test-maintainability | `landing_on_inactive_forces.rs:44-46` | New landing file rebuilds the embarked-location helper |

## Blockers

None.

## Majors

### [🟡 Major] TEST-047: No test fights a minor nation's unit whose controlling power is still active
* **Location**: `crates/naval_and_air_ops/tests/landing_on_inactive_forces.rs:67-89` (`assault_on_a_visible_unit_of_a_capitulated_power_is_rejected`, `unseen_unit_of_a_capitulated_power_stops_the_assault`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  fn assault_on_a_visible_unit_of_a_capitulated_power_is_rejected() {
      let mut world = world_with_finns_on_the_island("germany");
      reveal_island(&mut world);
  ```
* **Coverage Gap**:
  1. The amended rule turns on whether the controlling power is active. Every Finnish defender in the suite is placed with Germany or Finland capitulated, and every defender that is fought belongs to Germany itself.
  2. A repair that treats every hostile minor nation's unit as not fought (for example by testing for `NationId::Minor`) passes all four new tests and all existing assault tests. While Germany is still in the war, it would return `TargetOccupied` for a visible Finnish garrison, or stop the landing on an unseen one, which breaks §2.6 rule 1.
* **Recommended Tests**:
  1. Add the positive control on the same fixture with no capitulation:

     | Input | Expected Result |
     | :--- | :--- |
     | Finns on the revealed island, no capitulation | `validate` returns `Ok(())`; one `CombatDomain::Amphibious` report at `ISLAND` |
     | Same, island not revealed | One `CombatDomain::Amphibious` report at `ISLAND` |

  2. `world_with_finns_on_the_island` always capitulates a nation, so split that step out or make it optional.

### [🟡 Major] TEST-048: Stopped landings never show that support stays unused
* **Location**: `crates/naval_and_air_ops/tests/landing_on_inactive_forces.rs:19-26, 58-65` (`world_with_finns_on_the_island`, `assert_assault_is_stopped`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(after.turn_meta().combat_support, None);
  assert_eq!(revealed_hexes(after, "allies"), [hex(ISLAND)]);
  assert_eq!(outcome, &NavalAirOutcome::default());
  ```
* **Coverage Gap**:
  1. §2.6 resolves support only when rule 1 applies. The fixture has stale support but no CAS wing, bombarding ship or interceptor, so support has nothing to change.
  2. In `storm_shore`, `support_ground_attack` runs before `resolve_ground_combat`. A repair that detects the unfought unit after that call would fly the sortie, cost the wing strength, then stop the landing, and every assertion would still pass. `undefended_landing_uses_no_support` covers only an empty hex.
* **Recommended Tests**:
  1. In the unseen-unit case, place a UK bomber in Dover on CAS over `ISLAND` and a Finnish fighter in Posen on Air Superiority over `ISLAND`. Finland is still active, so its fighter is hostile, and both wings are in range.
  2. Assert that both `wing_state` values are unchanged and the outcome is empty. An anti-aircraft battery on the island would not work, because the island has no owner and `take_ground_fire` returns early.

### [🟡 Major] TEST-049: The new halt-beside-neutral test misses the reveal and copies the expected event
* **Location**: `crates/naval_and_air_ops/tests/task_force_movement.rs:284-305` (`move_halted_beside_a_neutral_fleet_reports_combat_and_neutral_contact`); event block copied from `:209-221` (`stopping_at_a_neutral_fleet_reports_contact_without_combat`)
* **Auditor(s)**: `sdd-egm-code-auditor-test-rigor`, `sdd-egm-code-auditor-test-maintainability`
* **Verbatim Evidence**:
  ```rust
  assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(6, 2)));
  only_report(&outcome.combat_reports, CombatDomain::Naval, at(7, 2));
  ```
* **What's Wrong**:
  1. §2.4 gives a move that ends beside a neutral fleet two effects: it reveals the hex and emits `NonCombatSeaContact`. The test pins only the event. The halted path is a separate branch of `move_task_force`, which today reveals only the contact hex to the acting side, so a repair that adds the event but not the reveal passes. The reveal assertion in the sibling test covers only `finish_voyage`.
  2. The 12-line `AnnotatedDomainEvent` literal and its `assert_eq!` repeat the sibling's at `:209-221` field for field, against the `AGENTS.md` rule on repeated blocks.
* **How to Fix**:
  1. Add `assert_eq!(revealed_hexes(&after, "allies"), [hex(at(6, 2)), hex(at(7, 2))]);`.
  2. Add a private helper `neutral_contact_event() -> AnnotatedDomainEvent` with a one-line doc comment and use it in both tests.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-050 | `landing_on_inactive_forces.rs:94-100` | The fixture reveals the island first, so the check that the assault shows the island to the Allies cannot fail for a capitulated nation's unit. | Also run the capitulated-Finland world without `reveal_island` and apply `assert_assault_is_stopped`. Keep the revealed case, which exposes the view mismatch. |
| TEST-051 | `naval_combat.rs:314-324`, also `:263-272` | The exact destroyed list pins ship-before-unit order, which §2.3.4 does not explicitly fix (`test-fidelity`). The destroyed-participant extraction also repeats the sunk-fleet test (`test-maintainability`). | Check membership plus length as the sibling does, or state the order in §2.3.4. Add a documented `destroyed_defenders(outcome)` helper for both tests. |
| TEST-052 | `naval_combat.rs:1-2` | The new test's doc comment cites INV-4, which the module doc's list of goals and invariants omits. | Add INV-4 to the module doc comment. |
| TEST-053 | `landing_on_inactive_forces.rs:44-46` | `assert_marines_stay_aboard` rebuilds the location that `aboard()` in `amphibious_operations.rs:70` appears to return. The auditor saw only that helper's opening lines. | Confirm the bodies match, then move `aboard()` into `common/forces.rs` and use it in both files. |

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | Plan still compares wasm32 against a native recording (practical-verification). |
| TEST-011 | RESOLVED | Empty-hex branch is covered (rigor). The stopped-landing branch is new (TEST-048). |
| TEST-013 | HONORED (REJECTED) | The no-sea-zone case was not reopened (fidelity). |
| TEST-014 | RESOLVED | wasm32 parity test is still in the plan (practical-verification). |
| TEST-017 | RESOLVED | New tests use the shared placement helpers (fidelity). |
| TEST-018 | RESOLVED | Shared fleet helpers are used (fidelity, maintainability). |
| TEST-023 | RESOLVED | The trial still targets fog-of-war leaks (practical-verification). |
| TEST-024 | RESOLVED | Rejections go through the one `assert_rejected` (fidelity). |
| TEST-033 | RESOLVED | Visible major-power garrison is tested (rigor, fidelity). The minor-nation control is new (TEST-047). |
| TEST-037 | RESOLVED | Neutral and allied coast cases are present (rigor, fidelity). |
| TEST-044 | RESOLVED for the reveal part | `task_force_movement.rs:93` asserts the Axis reveal (rigor). The other two parts were not re-checked. |
| TEST-045 | RESOLVED in the delta | Shared helpers are used in `ground_attack_support.rs` (maintainability). Other named files were not re-checked. |

Not re-checked this round: TEST-002 to TEST-010, TEST-012, TEST-015, TEST-016, TEST-019 to TEST-022, TEST-025 to TEST-032, TEST-034 to TEST-036, TEST-038 to TEST-043 and TEST-046. Iteration 2 confirmed those up to TEST-028. Those from TEST-029 on are recorded as accepted and have no later confirmation. For TEST-022 and TEST-046, the short build plan does not restate the steps, so `practical-verification` could not confirm them. It saw no sign that they were dropped.
