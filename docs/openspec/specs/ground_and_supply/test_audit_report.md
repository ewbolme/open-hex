---
sdd_report_id: TAR-ground_and_supply
sdd_subsystem_id: ground_and_supply
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/ground_and_supply/tests/combat_and_capture.rs", "crates/ground_and_supply/tests/wasm_parity.rs"]
---

# Test Audit Report: `ground_and_supply` (Iteration 3)

## Audit Summary

* **Verdict**: `APPROVED` (`0` 🔴 Blockers, `8` 🟡 Majors, `3` 🟢 Nits)
* **Active Finding Breakdown**: `8` active `🟡 Major` findings (`2` in-delta / amended `G-3` findings + `6` `[EARLIER-ROUND MISS]` findings in `new_in_cut` tests), `3` active `🟢 Nit` findings, `0` `[PRE-EXISTING]` findings.
* **Audited Scope**: Re-audit of the `5` modified active test files in `crates/ground_and_supply/tests/` following the Iteration 2 repair and cut-local `design.md` §2.3.4 #3 amendment (`G-3`, `INV-2`):
  * `ReadMode: "full"` (`2` files): `crates/ground_and_supply/tests/combat_and_capture.rs`, `crates/ground_and_supply/tests/wasm_parity.rs`.
  * `ReadMode: "delta"` (`3` files, plus untouched sibling checks for amended `G-3`/`INV-2`): `crates/ground_and_supply/tests/ground_execution.rs`, `crates/ground_and_supply/tests/supply_solver.rs`, `crates/ground_and_supply/tests/validation_and_costs.rs`.
  * Unchanged files carried forward from Iteration 2 (`FileStatus: "unchanged"`): `crates/ground_and_supply/tests/common/mod.rs` (0 prior findings; inspected as called helper), `crates/ground_and_supply/tests/engine_and_conformance.rs` (0 prior findings; inspected as amended `G-3`/`INV-2` sibling), and `crates/ground_and_supply/tests/calendar_and_weather.rs` (prior Nit `TEST-011` explicitly `DEFERRED` by engineer).
* **Active Auditors Completed**:
  * `sdd_egm_code_auditor_test_rigor` (`compacted: false`) — `0` Blockers, `8` Majors, `3` Nits
  * `sdd_egm_code_auditor_test_fidelity` (`compacted: false`) — `🟢 PASS`
  * `sdd_egm_code_auditor_test_maintainability` (`compacted: false`) — `🟢 PASS`
* **Pruned Tiers**:
  * `sdd_egm_code_auditor_eval_rigor`: `🟢 FAST_PASS: No eval files to audit` (`design.md` Section 4 declares exclusively `unit` and `linter` tiers; `Eval Scope: None`).
* **Compaction & Clean-Audit Hygiene**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: `["crates/ground_and_supply/tests/combat_and_capture.rs", "crates/ground_and_supply/tests/wasm_parity.rs"]` (the 2 active test files audited in `full` mode this round with all dispatched auditors reporting `compacted: false`; the 3 `delta`-mode files were already recorded as cleanly full-audited in Iteration 2).

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :--- | :--- |
| TEST-001 | RESOLVED | Cut-local amendment to `design.md` §2.3.4 #3 (lines 255 & 264) pins `friendly_ground_unit_at` non-access -> `BelligerentRequired` and `spotted_ground_unit_at` -> `TargetOccupied`; `validator_move_field_hq_enforces_ownership_occupancy_and_zoc_precedence` covers both cross-side non-belligerent `italy_infantry_1` at `(1, 2)` and ZOC-free spotted hostile `germany_hq_occupant` at `(3, 4)` (`tests/validation_and_costs.rs`). |
| TEST-002 | RESOLVED | `attack_non_adjacent_spotted_enemy` targets visible `(3, 1)` from `uk_port_attacker` at `(3, 5)` and explicitly asserts `is_hex_visible(sandbox_hex_id(3, 1))` (`tests/validation_and_costs.rs`). |
| TEST-003 | RESOLVED | `attacker_hex_mismatch_on_adjacent_land_hex` uses adjacent land hex `(3, 0)` (`hex_distance == 1` to `(3, 1)`) so only the `attacker_hex` location guard can reject the request (`tests/combat_and_capture.rs`). |
| TEST-004 | RESOLVED | Third capture step in `capture_land_hex_evacuates_overrun_field_hq_by_total_order` leaves only hostile-ZOC unoccupied `(1, 0)` vs non-ZOC hostile-occupied `(2, 1)`, strictly proving non-friendly occupant exclusion (`tests/combat_and_capture.rs`). |
| TEST-005 | RESOLVED | `recompute_supply_applies_all_edge_cost_components_accurately` asserts exact `supply_at(&world, 4, 0) == 15` (`infra_damage = 140` clamp) and `supply_at(&world, 3, 0) == 46` (`air_interdiction = 160` clamp) under `RoughSeasStorm` (`tests/supply_solver.rs`). |
| TEST-006 | RESOLVED | Five multi-behavior tests in `tests/combat_and_capture.rs` were split into focused single-behavior tests with `build_retreat_boundary_world` and `assert_retreat_boundary_quadrant` extracted and zero dropped assertions. |
| TEST-007 | RESOLVED | Tight-fuel `MoveUnit`, mechanized `AttackHex`, and `AttackHex`/`EntrenchUnit` validator tests in `tests/ground_execution.rs` and `tests/validation_and_costs.rs` were split into single-behavior one-screen tests. |
| TEST-008 | RESOLVED | `playthrough_bundle` in `tests/wasm_parity.rs` now clones and trims `common::sandbox_bundle()` with `playthrough_map()` extracted and unused imports removed while preserving full Turn-2 parity. |
| TEST-009 | RESOLVED | Unseen `air_interdiction` validation test seeds `uk_armor_1` with exact `4` MP (zero slack) and asserts `!is_hex_visible` on `(6, 2)` and `(7, 2)` (`tests/validation_and_costs.rs`). |
| TEST-010 | RESOLVED | Added `!retreated_defender.has_acted`, `att_zero_fort_aa` absence from `defender_participants`, and `defender_losses_bps == 9_000` assertions (`tests/combat_and_capture.rs`). |
| TEST-011 | HONORED (REJECTED/DEFERRED) | `DEFERRED` by engineer on untouched `tests/calendar_and_weather.rs` (zero Blockers/Majors; Allies-only rollover and Axis multi-power ordering already covered); honored and not reopened. |
| TEST-012 | RESOLVED | All four `*_coord` abbreviations (`from_coord`, `to_coord`, `hq_coord`, `expected_coord`) renamed to `*_coordinate` (`tests/validation_and_costs.rs`, `tests/combat_and_capture.rs`). |
| TEST-013 | RESOLVED | `visible_step_cost` and `assert_economy_frame_with_fuel_delta` doc comments aligned to parameter names, and `isolated_baseline_bundle` extracted in `tests/supply_solver.rs`. |

---

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `tests/validation_and_costs.rs:1107-1155` | MoveFieldHq lacks friendly-access-occupied positive control on amended G-3 rule |
| TEST-002 | 🟡 Major | `test_rigor` | `tests/validation_and_costs.rs:554-620` | MoveUnit omits intermediate spotted-occupant rejection and hostile-territory entry validation |
| TEST-003 | 🟡 Major | `test_rigor` | `tests/combat_and_capture.rs:987-1016` | [EARLIER-ROUND MISS] INV-5 read-only CombatSupportInput preservation never asserted after combat |
| TEST-004 | 🟡 Major | `test_rigor` | `tests/validation_and_costs.rs:894-910` | [EARLIER-ROUND MISS] Exact fuel-equality boundary untested in GroundActionValidator |
| TEST-005 | 🟡 Major | `test_rigor` | `tests/validation_and_costs.rs:208-228` | [EARLIER-ROUND MISS] step_movement_cost_visible omits rail discount and four terrain types |
| TEST-006 | 🟡 Major | `test_rigor` | `tests/validation_and_costs.rs:1211-1222` | [EARLIER-ROUND MISS] ReassignCommand never tests FieldHq as valid destination |
| TEST-007 | 🟡 Major | `test_rigor` | `tests/ground_execution.rs:1080-1089` | [EARLIER-ROUND MISS] Non-advancing LandHex attacker entrenchment preservation is untested |
| TEST-008 | 🟡 Major | `test_rigor` | `tests/combat_and_capture.rs:2074-2155` | [EARLIER-ROUND MISS] Overrun FieldHq evacuation lowest-HexId tie-breaker is untested |
| TEST-009 | 🟢 Nit | `test_rigor` | `tests/combat_and_capture.rs:1226-1234` | assert_retreat_boundary_quadrant wildcard ignores allow_retreat_false_blocks_retreat and typos |
| TEST-010 | 🟢 Nit | `test_rigor` | `tests/combat_and_capture.rs:273-280` | resolve_ground_combat preconditions omit adjacent target_hex and Embarked sea_hex mismatches |
| TEST-011 | 🟢 Nit | `test_rigor` | `tests/ground_execution.rs:423-433` | Tight-fuel normal completion test omits final hex and remaining MP |

---

## Blocker Findings

None.

---

## Major Findings

### [🟡 Major] TEST-001: `MoveFieldHq` Lacks a Friendly-Access-Occupied Positive Control on Amended `G-3` Occupancy Rule
* **Location**: `crates/ground_and_supply/tests/validation_and_costs.rs:1107-1155` (`validator_move_field_hq_enforces_ownership_occupancy_and_zoc_precedence`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        validate_live(
            &world,
            &ground_turn_action(GroundAction::MoveFieldHq {
                command_node_id: slug("uk_hq_west"),
                target_hex: HexCoord::new(7, 1),
  ```
* **Coverage Gap**:
  1. Amended `design.md` §2.3.4 #3 (line 264) and §2.3.4 #4 (line 291) allow `MoveFieldHq` onto a friendly-access-occupied hex (`can_share_friendly_access == true`), rejecting only same-side non-belligerent `friendly_ground_unit_at` occupants (`BelligerentRequired`) and `spotted_ground_unit_at` occupants (`TargetOccupied`).
  2. Across `validation_and_costs.rs`, `ground_execution.rs`, and `wasm_parity.rs`, every passing `MoveFieldHq` targets an unoccupied hex (`(2, 0)`, `(7, 1)`, or `(1, 0)` after `uk_infantry_1` vacated it).
  3. If `GroundActionValidator` rejected all `view.friendly_ground_unit_at(target_hex).is_some()` occupants with `BelligerentRequired` (omitting the `!can_share_friendly_access` guard), or if `execute_ground_action` defensively halted on any `world.ground_unit_at(target_hex).is_some()`, every existing test would still pass green.
* **Recommended Tests**:
  1. Add a positive control in `validator_move_field_hq_enforces_ownership_occupancy_and_zoc_precedence` asserting `MoveFieldHq` onto a ZOC-free UK hex occupied by a friendly-access unit (such as `(1, 0)` holding `uk_infantry_1` or `(2, 2)` holding `uk_armor_1`) returns `Ok(())`.
  2. Add an execution check in `crates/ground_and_supply/tests/ground_execution.rs` verifying `execute_ground_action` relocates a `FieldHq` onto a friendly-access-occupied hex cleanly.

### [🟡 Major] TEST-002: `MoveUnit` Validation Omits Intermediate `spotted_ground_unit_at` Rejection (Amended `G-3`) and Hostile-Owned Territory Entry
* **Location**: `crates/ground_and_supply/tests/validation_and_costs.rs:554-620` (`validator_move_unit_checks_geometry_terrain_occupancy_and_resources`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            GroundAction::MoveUnit {
                unit_id: slug("uk_infantry_1"),
                path: vec![HexCoord::new(2, 0)],
            },
            ValidationErrorCode::TargetOccupied,
  ```
* **Coverage Gap**:
  1. Both `spotted_hostile_occupant` (`[(2, 0)]`) and `spotted_non_belligerent_occupant` (`[(3, 2)]`) in `validator_move_unit_checks_geometry_terrain_occupancy_and_resources` are 1-step terminal paths. If `GroundActionValidator` accidentally gated `view.spotted_ground_unit_at(hex).is_some()` under `if is_terminal` (mirroring friendly-access transit), transiting through spotted `italy_infantry_1` (`[(3, 2), (4, 2)]`) or spotted `germany_infantry_1` (`[(2, 0), (1, 0)]`, where `(2, 0)` itself is not in enemy ZOC) would falsely validate `Ok(())` while every test remains green.
  2. Across all 13 passing `MoveUnit` paths validated via `GroundActionValidator` or `GroundSliceEngine::apply_action` in the crate, every step enters only friendly-owned or unowned (`None`) hexes—none enter unoccupied hostile-owned territory (`can_attack_or_raid == true`, `design.md` §2.3.4 #3 line 254). Omitting `|| can_attack_or_raid(...)` from `GroundActionValidator`'s diplomatic territory check passes the entire suite.
* **Recommended Tests**:
  1. Add multi-step intermediate spotted-occupant negative cases in `validator_move_unit_checks_geometry_terrain_occupancy_and_resources`:
     | Case | Path | Expected Result |
     | :--- | :--- | :--- |
     | Intermediate spotted hostile | `[(2, 0), (1, 0)]` | `Err(ValidationErrorCode::TargetOccupied)` |
     | Intermediate spotted cross-side non-belligerent | `[(3, 2), (4, 2)]` | `Err(ValidationErrorCode::TargetOccupied)` |
  2. Add a positive control validating `MoveUnit` into an unoccupied adjacent German-owned land hex and asserting `Ok(())`.

### [🟡 Major] TEST-003: [EARLIER-ROUND MISS] `INV-5` Read-Only `CombatSupportInput` Preservation Is Never Asserted After Combat
* **Location**: `crates/ground_and_supply/tests/combat_and_capture.rs:987-1016` (`resolve_ground_combat_applies_shore_bombardment_and_clamps_support_modifiers`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let support_outcome =
        resolve_ground_combat(&mut support_world, &support_request).expect("clamped support");
    let support_report = &support_outcome.combat_reports[0];
    assert!(support_report.cas_applied);
    assert!(support_report.shore_bombardment_applied);
  ```
* **Coverage Gap**:
  1. `design.md` §2.4 `INV-5` (line 375) requires `ground_and_supply` to read—never clear—`CombatSupportInput` (clearing belongs strictly to Cut 10/11).
  2. All five tests calling `set_combat_support` (`combat_and_capture.rs:504, 844, 949, 1148` and `ground_execution.rs:545`) verify combat modifiers and reports, but none assert that the seeded `CombatSupportInput` entry remains intact in `WorldState` after `resolve_ground_combat` or `execute_ground_action` completes.
  3. An implementation that removes or clears `CombatSupportInput` after applying it passes the entire test suite.
* **Recommended Tests**:
  1. Assert in `resolve_ground_combat_applies_shore_bombardment_and_clamps_support_modifiers` (and/or `resolve_ground_combat_matches_exact_modifiers_prng_and_participants`) that the seeded `CombatSupportInput` entry on `target_hex` remains present and equal to the pre-combat input after `resolve_ground_combat` returns.

### [🟡 Major] TEST-004: [EARLIER-ROUND MISS] Exact Fuel-Equality Boundary (`fuel == required_cost`) Is Untested in `GroundActionValidator`
* **Location**: `crates/ground_and_supply/tests/validation_and_costs.rs:894-910` (`validator_attack_hex_enforces_targeting_diplomacy_and_fuel_guards`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let mut low_fuel_economy = world.economy().stockpiles["uk"].clone();
    low_fuel_economy.fuel = 1;
    world
        .set_power_economy(&slug("uk"), low_fuel_economy)
        .expect("set UK fuel = 1");
  ```
* **Coverage Gap**:
  1. `validator_attack_hex_enforces_targeting_diplomacy_and_fuel_guards` checks mechanized `AttackHex` failure at `fuel == 1` (`< attack_fuel_cost(4) == 2`), while every passing `AttackHex` across `validation_and_costs.rs` and `ground_execution.rs` runs with `fuel == 200` (or `fuel_use == 0`).
  2. Similarly, `validator_move_unit_checks_geometry_terrain_occupancy_and_resources` (`validation_and_costs.rs:623-646`) checks `fuel == 0` (`< 1`) and `fuel == 200`, never validating `MoveUnit` at `fuel == move_fuel_cost(...)`.
  3. Replacing `>=` with `>` in `GroundActionValidator`'s fuel checks for `AttackHex` or `MoveUnit` leaves every validator test green.
* **Recommended Tests**:
  1. Add exact-boundary positive checks alongside the low-fuel failure checks:
     | Action | `fuel` | Required Cost | Expected Result |
     | :--- | ---: | ---: | :--- |
     | Mechanized `uk_armor_1` `AttackHex` | `1` | `2` | `Err(ValidationErrorCode::InsufficientResources)` |
     | Mechanized `uk_armor_1` `AttackHex` | `2` | `2` | `Ok(())` |
     | Mechanized `uk_armor_1` 1-step `MoveUnit` | `0` | `1` | `Err(ValidationErrorCode::InsufficientResources)` |
     | Mechanized `uk_armor_1` 1-step `MoveUnit` | `1` | `1` | `Ok(())` |

### [🟡 Major] TEST-005: [EARLIER-ROUND MISS] `step_movement_cost_visible` Omits `rail` Discount and Four Land Terrain Types (`Desert`, `Urban`, `Hills`, `Tundra`)
* **Location**: `crates/ground_and_supply/tests/validation_and_costs.rs:208-228` (`step_movement_cost_visible_applies_terrain_road_edges_weather_and_fow_interdiction`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let clear_cases = [
        ("plains_road_to_road_min_one", (0, 1), (1, 1), 1_u8),
        ("mountain_road_to_road_river", (1, 1), (2, 1), 3),
        ("off_road_to_road_no_discount", (1, 0), (2, 1), 3),
        ("marsh_adjacent_north", (2, 1), (2, 0), 3),
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.4 #1 (lines 239–240) pins base MP costs across all 8 land terrains (`Plains | Desert | Urban = 1`, `Forest | Hills | Tundra = 2`, `Marsh | Mountain = 3`) and a `-1` infrastructure discount whenever both endpoints have `(rail || road)`.
  2. Only `Plains`, `Forest`, `Marsh`, `Mountain`, and `road`-to-`road` are exercised anywhere in the suite; `Desert`, `Urban`, `Hills`, `Tundra`, and `rail` are never tested in movement cost calculation.
  3. Checking `from.road && to.road` (omitting `rail`) or mis-mapping any of the 4 untested terrains passes every test.
* **Recommended Tests**:
  1. Extend `step_movement_cost_visible_applies_terrain_road_edges_weather_and_fow_interdiction` with table-driven cases for `Desert` (`1`), `Urban` (`1`), `Hills` (`2`), `Tundra` (`2`), and a `rail`-to-`rail` (or `rail`-to-`road`) step on a cost-`>= 2` terrain (such as `Forest`, `Hills`, or `Mountain`) verifying the `-1` discount applies for `rail`.

### [🟡 Major] TEST-006: [EARLIER-ROUND MISS] `ReassignCommand` Never Tests `CommandNodeKind::FieldHq` as a Valid Operational Destination
* **Location**: `crates/ground_and_supply/tests/validation_and_costs.rs:1211-1222` (`validator_reassign_command_enforces_ownership_and_operational_node_rules`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            &ground_turn_action(GroundAction::ReassignCommand {
                target: CommandableEntityRef::GroundUnit {
                    id: slug("uk_infantry_1"),
                },
                new_command_node_id: slug("uk_theater_reserve"),
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.4 #3 (line 266) requires `ReassignCommand` to accept any operational (`TheaterBranchCommand | FieldHq`) command node owned by `active_power`.
  2. Every passing `ReassignCommand` test across `validation_and_costs.rs`, `ground_execution.rs`, `engine_and_conformance.rs`, and `wasm_parity.rs` targets strictly `uk_theater_reserve` (`TheaterBranchCommand`).
  3. An implementation that accepts only `CommandNodeKind::TheaterBranchCommand` and rejects `CommandNodeKind::FieldHq` passes 100% of the suite.
* **Recommended Tests**:
  1. Assert `ReassignCommand` targeting `uk_hq_west` (e.g., reassigning `uk_armor_1` from `uk_theater_west` to `uk_hq_west`) returns `Ok(())` in `validator_reassign_command_enforces_ownership_and_operational_node_rules` and commits cleanly via `execute_ground_action` in `ground_execution.rs`.

### [🟡 Major] TEST-007: [EARLIER-ROUND MISS] Non-Advancing `LandHex` Attacker `entrenchment` Preservation Is Untested
* **Location**: `crates/ground_and_supply/tests/ground_execution.rs:1080-1089` (`attack_hex_non_advancing_repulse_deducts_mechanized_fuel_and_preserves_economy_frame`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
            hex: sandbox_hex_id(2, 2)
        }
    );
    assert!(repulsed_armor.has_acted);
    assert_eq!(repulsed_armor.movement_points_remaining, 0);
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.4 #4 (line 289) and §2.3.5 #3 (line 342) specify that `resolve_ground_combat` resets `entrenchment = 0` strictly when the attacker advances into `target_hex`, never clearing `entrenchment` on a non-advancing attacker.
  2. Every non-advancing combat test across `ground_execution.rs` and `combat_and_capture.rs` attacks with `entrenchment == 0`, so unconditionally zeroing `attacker.entrenchment` on all surviving `LandHex` attackers passes every test.
* **Recommended Tests**:
  1. Seed `uk_armor_1` with `entrenchment = 2` before the repulsed `AttackHex` in `attack_hex_non_advancing_repulse_deducts_mechanized_fuel_and_preserves_economy_frame` and assert `repulsed_armor.entrenchment == 2` afterward.

### [🟡 Major] TEST-008: [EARLIER-ROUND MISS] Overrun `FieldHq` Evacuation Lowest-`HexId` Tie-Breaker on Equal `(zoc, occupied, distance)` Is Untested
* **Location**: `crates/ground_and_supply/tests/combat_and_capture.rs:2074-2155` (`capture_land_hex_evacuates_overrun_field_hq_by_total_order`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert_eq!(
        evacuation_world.entities().command_nodes["uk_hq_west"].kind,
        CommandNodeKind::FieldHq {
            hex: HexCoord::new(0, 0)
        },
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.5 #4 (line 351) pins the 4-tuple evacuation total order `(in_hostile_zoc, is_occupied_by_ground_unit, hex_distance, hex_id)`.
  2. Existing tests exercise `in_hostile_zoc` vs `is_occupied`, `is_occupied` vs `hex_distance`, `hex_distance` vs `hex_id`, and non-friendly occupant exclusion, but no test presents two candidates tied on `(in_hostile_zoc, is_occupied, hex_distance)` with different `HexId`s.
  3. Comparing with `<=` instead of `<` (or reversing candidate iteration) so the highest `HexId` wins ties passes every test.
* **Recommended Tests**:
  1. Add a tie-breaker step in `capture_land_hex_evacuates_overrun_field_hq_by_total_order` presenting two unoccupied, non-ZOC, equal-distance candidates with distinct `HexId`s (e.g., `(1, 0)` [`HexId(1)`] vs `(1, 2)` [`HexId(25)`] from `(1, 1)`) and assert evacuation strictly selects the lower `HexId`.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-009 | `crates/ground_and_supply/tests/combat_and_capture.rs:1226-1234` | `assert_retreat_boundary_quadrant`'s wildcard `_ => {}` silently skips pre-verification of `"allow_retreat_false_blocks_retreat"` and masks any future case-label typo. | Add an explicit `"allow_retreat_false_blocks_retreat"` arm asserting retreat-trigger conditions hold, and replace `_ => {}` with `unexpected => panic!("unhandled retreat quadrant label: {unexpected}")`. |
| TEST-010 | `crates/ground_and_supply/tests/combat_and_capture.rs:273-280` | `resolve_ground_combat` precondition checks omit adjacent `defender_hex_mismatch` (`target_hex`) and `Embarked` `task_force.sea_hex` mismatch cases. | Add adjacent `defender_hex_mismatch` (`uk_infantry_1` at `(2, 1)` vs `germany_infantry_1` with `target_hex: (2, 0)`) and `embarked_sea_hex_mismatch` (`canada_infantry_1` at `(5, 5)` with `attacker_hex: (4, 5)` targeting `(5, 4)`). |
| TEST-011 | `crates/ground_and_supply/tests/ground_execution.rs:423-433` | `move_unit_tight_fuel_normal_completion_clamps_non_negatively` asserts fuel clamping and `CINV-6` without asserting final location `(6, 2)` or remaining MP (`2`). | Assert `uk_armor_1.location == GroundUnitLocation::LandHex { hex: sandbox_hex_id(6, 2) }` and `uk_armor_1.movement_points_remaining == 2`. |
