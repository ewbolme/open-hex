---
sdd_report_id: TAR-naval_and_air_ops
sdd_subsystem_id: naval_and_air_ops
review_dispatch: "batch; peak 4/4; eligible 4; none"
test_audit_verdict: CHANGES_REQUESTED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/naval_and_air_ops/tests/air_missions.rs", "crates/naval_and_air_ops/tests/amphibious_operations.rs", "crates/naval_and_air_ops/tests/common/actions.rs", "crates/naval_and_air_ops/tests/common/exchange.rs", "crates/naval_and_air_ops/tests/common/forces.rs", "crates/naval_and_air_ops/tests/common/mod.rs", "crates/naval_and_air_ops/tests/common/scenario.rs", "crates/naval_and_air_ops/tests/common/session.rs", "crates/naval_and_air_ops/tests/common_checks.rs", "crates/naval_and_air_ops/tests/convoy_operations.rs", "crates/naval_and_air_ops/tests/facility_reconciliation.rs", "crates/naval_and_air_ops/tests/ground_attack_support.rs", "crates/naval_and_air_ops/tests/landing_and_air_validation.rs", "crates/naval_and_air_ops/tests/naval_combat.rs", "crates/naval_and_air_ops/tests/naval_validation.rs", "crates/naval_and_air_ops/tests/public_surface.rs", "crates/naval_and_air_ops/tests/task_force_movement.rs", "crates/naval_and_air_ops/tests/turn_resets.rs", "crates/naval_and_air_ops/tests/wasm_parity.rs"]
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
