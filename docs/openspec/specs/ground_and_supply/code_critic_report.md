---
sdd_report_id: CCR-ground_and_supply
sdd_subsystem_id: ground_and_supply
sdd_status: OK
sdd_code_verdict: CHANGES_REQUESTED
active_agents:
  - sdd_egm_code_auditor_authenticity
  - sdd_egm_code_auditor_security
  - sdd_egm_code_auditor_runtime_resilience
  - sdd_egm_code_auditor_general
  - sdd_egm_code_auditor_contract_readability
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - Cargo.toml
  - crates/ground_and_supply/Cargo.toml
  - crates/ground_and_supply/src/calendar.rs
  - crates/ground_and_supply/src/capture.rs
  - crates/ground_and_supply/src/combat.rs
  - crates/ground_and_supply/src/diplomacy.rs
  - crates/ground_and_supply/src/engine.rs
  - crates/ground_and_supply/src/error.rs
  - crates/ground_and_supply/src/executor.rs
  - crates/ground_and_supply/src/lib.rs
  - crates/ground_and_supply/src/movement.rs
  - crates/ground_and_supply/src/supply.rs
  - crates/ground_and_supply/src/turn_lifecycle.rs
  - crates/ground_and_supply/src/types.rs
  - crates/ground_and_supply/src/validator.rs
iteration: 1
---

# Code Critic Report: `ground_and_supply` (Iteration 1)

## 1. Executive Summary

* **Verdict**: `CHANGES_REQUESTED` (`Status: OK`)
* **Active Finding Totals**: **1 🔴 Blocker**, **6 🟡 Major**, **2 🟢 Nit** (all active findings are from the initial full Iteration 1 audit; 0 `[EARLIER-ROUND MISS]`).
* **Pre-Existing (Untouched, Non-Blocking) Observations**: **1** (brownfield `Cargo.toml` `serde_json` floor; excluded from active counts and verdict).
* **Swarm Execution & Lens Outcomes**:
  * `authenticity`: Completed (`compacted: false`) — 0 Blocker, 3 Major, 0 Nit. Verified genuine deterministic implementations, panic-free lints, real `FowSession`/`testkit` conformance, and zero stubs or mock illusions.
  * `security`: Completed (`compacted: false`) — `🟢 PASS` on Cut 4 production code; 1 `[PRE-EXISTING]` brownfield observation in root `Cargo.toml`.
  * `runtime_resilience`: Completed (`compacted: false`) — `🟢 PASS` (0 findings). Verified bounded Dijkstra loops, checked/saturating arithmetic, and panic-free error handling.
  * `general`: Completed (`compacted: false`) — 1 Blocker, 1 Major, 0 Nit. Identified a `CINV-2` rejection oracle in `MoveUnit` and a matching validator/executor mismatch in `AttackHex` when an opposing minor unit's controlling major power has capitulated.
  * `contract_readability`: Completed (`compacted: false`) — 0 Blocker, 2 Major, 2 Nit. Checked `AGENTS.md` doc-comment, naming, and layout rules across all target files.
  * `agentic_security`: Pruned pre-dispatch (`design.md` declares `Eval Scope: None` with zero prompt/skill/agent blueprint files in scope) — `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
  * `prompt_governance`: Pruned pre-dispatch (`design.md` declares `Eval Scope: None` with zero prompt/skill/agent blueprint files in scope) — `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Compaction & Clean Full-Audit Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: All 15 target production files (`Cargo.toml`, `crates/ground_and_supply/Cargo.toml`, and all 13 `crates/ground_and_supply/src/*.rs` modules) completed full-mode review with `compacted: false` across every covering lens.

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :---: | :--- | :--- | :--- |
| `CODE-001` | 🔴 Blocker | `general` | `crates/ground_and_supply/src/executor.rs:374-395, 430-447` (`plan_hostile_surprise_encounter`, `evaluate_occupied_move_step`) | Unseen capitulated-controller minor causes CINV-2 error in MoveUnit |
| `CODE-002` | 🟡 Major | `general` | `crates/ground_and_supply/src/validator.rs:336-350` (`validate_attack_hex`) | Validator accepts AttackHex against spotted capitulated-controller minor |
| `CODE-003` | 🟡 Major | `authenticity` | `crates/ground_and_supply/src/executor.rs:1007-1047` (`validate_move_field_hq_target`, `execute_move_field_hq`) | MoveFieldHq executor skips active same-side non-belligerent occupancy rejection |
| `CODE-004` | 🟡 Major | `authenticity` | `crates/ground_and_supply/src/turn_lifecycle.rs:124-169` (`validate_turn_transition_cursor`) | Reachable Phase 1 error guards in run_land_turn_transition lack tests |
| `CODE-005` | 🟡 Major | `authenticity` | `crates/ground_and_supply/src/validator.rs:510-555`, `crates/ground_and_supply/src/executor.rs:236-347, 818-1117` (`validate_reassign_command`, `execute_ground_action`) | ReassignCommand variants, friendly MoveFieldHq, and direct executor guards untested |
| `CODE-006` | 🟡 Major | `contract_readability` | `crates/ground_and_supply/src/movement.rs:223-242` (`move_fuel_cost`, `attack_fuel_cost`) | move_fuel_cost and attack_fuel_cost docs omit input and output contracts |
| `CODE-007` | 🟡 Major | `contract_readability` | `crates/ground_and_supply/src/combat.rs:1180-1190` (`resolve_ground_combat`) | resolve_ground_combat doc comment omits input and outcome contracts |
| `CODE-008` | 🟢 Nit | `contract_readability` | `crates/ground_and_supply/src/executor.rs:331-341` (`validate_move_unit_path`, `plan_move_unit`, `execute_attack_hex`, `validate_move_field_hq_target`) | Repeated fuel stockpile lookup and ~110-line functions in executor.rs |
| `CODE-009` | 🟢 Nit | `contract_readability` | `crates/ground_and_supply/src/movement.rs:32-36` (`direction_between_coords`), `crates/ground_and_supply/src/supply.rs:232` (`slot_ref`) | Abbreviated identifiers direction_between_coords and slot_ref violate naming rules |

---

### [🔴 Blocker] CODE-001: Unseen Hostile Minor Under a Capitulated Controlling Major Power Turns `MoveUnit` Into a `CINV-2` Rejection Oracle Error
* **Location**: `crates/ground_and_supply/src/executor.rs:374-395, 430-447` (`plan_hostile_surprise_encounter`, `evaluate_occupied_move_step`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
    if world
        .can_attack_or_raid(active_power, &occupant.owner_nation)
        .map_err(map_sim_error)?
    {
        tracker.halting_hex = tracker.last_unoccupied_hex;
  ```
  ```rust
    let pre_drawn_rolls = if hex_distance(halting_coordinate, step_coordinate) == 1 {
        // Pre-validate ambush combatant preconditions in Phase 1 so Phase 2 Step 5 cannot fail.
        let _ = resolve_active_controller(world, &occupant.owner_nation)?;
  ```
* **What's Wrong**:
  1. In a `CINV-6`-valid `WorldState` where an opposing major power `G` has capitulated (`world.capitulate_nation(&NationId::Major { id: G })` sets `G.capitulated = true` without capitulating aligned minors or removing their units), an aligned minor `M` can remain `spawned == true`, `capitulated == false`, and `belligerent == true` with a ground unit `E` occupying an unseen hex `step_hex` (for example, adjacent across a strait from an unoccupied step or adjacent to a moving unit with `sensor_range == 0`) on an unowned or `M`-owned hex.
  2. When an active opposing belligerent power `P` issues `GroundAction::MoveUnit` entering `step_hex` with `hex_distance(halting_hex, step_hex) == 1`, `GroundActionValidator` accepts the order (`Ok(())`) because `E` is hidden and `can_attack_or_raid(P, M)` is `Ok(true)`.
  3. During Phase 1 of `execute_ground_action`, `evaluate_occupied_move_step` sees `world.can_attack_or_raid(...) == Ok(true)`, calls `plan_hostile_surprise_encounter`, and executes `resolve_active_controller(world, &occupant.owner_nation)?` at line 376. Because `G.capitulated == true`, this fails with `GroundErrorCode::PreconditionFailed` (`"controlling major power has capitulated"`), causing `GroundSliceEngine::apply_action` to return `Err(ApplyActionError::Engine(FowError { code: FowErrorCode::SimCoreError, .. }))` with zero movement and no recon reveal. An unseen enemy unit thus aborts a validated move with an error, violating `CINV-2` / `INV-2` (`design.md` §2.3.4 #4: hidden-state outcomes must never return errors) and creating a Fog-of-War rejection oracle.
* **How to Fix**:
  1. In `evaluate_occupied_move_step` (`crates/ground_and_supply/src/executor.rs:430-447`), require `resolve_active_controller(world, &occupant.owner_nation).is_ok()` in addition to `world.can_attack_or_raid(active_power, &occupant.owner_nation)?` before dispatching to `plan_hostile_surprise_encounter`.
  2. Otherwise fall through to the existing `MoveUnitDisposition::NonHostileHalt { occupant_hex: step_hex }` branch so unseen units owned by minors of a capitulated controlling power always halt cleanly at `last_unoccupied_hex` (`final_remaining_mp = 0`, `final_has_acted = true`), reveal `step_hex` via `apply_recon_sweep`, and resolve without combat or error.
* **Tests to Add**: Add a regression test in `crates/ground_and_supply/tests/ground_execution.rs` where a moving unit enters an unseen adjacent hex occupied by a belligerent minor unit whose controlling major power has capitulated, asserting `apply_action` succeeds (`Ok`), halts in `last_unoccupied_hex` with `0` remaining MP, reveals the occupied hex, resolves zero combat, and preserves `WorldState::verify_cinv6()`.

### [🟡 Major] CODE-002: `GroundActionValidator::validate_attack_hex` Accepts Attacks Against a Spotted Minor Whose Controlling Major Power Has Capitulated
* **Location**: `crates/ground_and_supply/src/validator.rs:336-350` (`validate_attack_hex`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
    let spotted_defender = view.spotted_ground_unit_at(target_hex).ok_or_else(|| {
        ValidationError::new(
            ValidationErrorCode::InvalidTarget,
            "attack target hex does not contain a spotted non-friendly land unit",
        )
    })?;
    let can_attack = can_attack_or_raid(view, view.active_power(), &spotted_defender.owner_nation)
        .unwrap_or(false);
    if !can_attack {
        return Err(ValidationError::new(
            ValidationErrorCode::BelligerentRequired,
            "attacking this target requires pair-wise belligerent war status",
        ));
    }
  ```
* **What's Wrong**: When a major power `G` has capitulated while its aligned minor `M` remains `spawned == true`, `capitulated == false`, and `belligerent == true`, `validate_attack_hex` finds `M`'s spotted unit via `view.spotted_ground_unit_at(target_hex)` and checks `can_attack_or_raid` (which does not inspect the controller's `capitulated` flag), returning `Ok(())`. Calling `engine.apply_action` then hits `resolve_active_controller(world, &defender.owner_nation)` inside `validate_combat_preconditions` (`combat.rs:660`) and fails with `ApplyActionError::Engine(FowError { code: FowErrorCode::SimCoreError, message: "controlling major power has capitulated" })` instead of a clean validation rejection. Because `controlling_major_power` and its `capitulated` state are public in `ValidationView`, validator and executor contracts drift on this legal `WorldState`.
* **How to Fix**: In `validate_attack_hex` (`crates/ground_and_supply/src/validator.rs:342-350`), after verifying `can_attack_or_raid`, inspect `view.nation_diplomatic_status(&spotted_defender.owner_nation)` and `view.major_power_view(&controller)` to ensure the defender has an active, non-capitulated controlling major power, returning `Err(ValidationError::new(ValidationErrorCode::RuleViolation, ...))` when absent or capitulated.
* **Tests to Add**: Add a test in `crates/ground_and_supply/tests/validation_and_costs.rs` (and/or `tests/ground_execution.rs`) asserting that `GroundActionValidator::validate` rejects `AttackHex` against a spotted minor whose controlling major power has capitulated with `ValidationErrorCode::RuleViolation` and that `GroundSliceEngine::apply_action` returns `ApplyActionError::Validation` rather than `ApplyActionError::Engine`.

### [🟡 Major] CODE-003: `MoveFieldHq` Direct Executor Omits Phase 1 Active Same-Side Non-Belligerent Occupancy Rejection
* **Location**: `crates/ground_and_supply/src/executor.rs:1007-1047` (`validate_move_field_hq_target`, `execute_move_field_hq`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
    let blocked_by_non_friendly_occupant =
        if let Some(occupant_id) = world.ground_unit_at(target_hex) {
            let occupant = world
                .entities()
                .ground_units
                .get(occupant_id)
                .ok_or_else(|| {
                    GroundError::new(
                        GroundErrorCode::SimCoreError,
                        "indexed occupying ground unit is missing from entity table",
                    )
                })?;
            !world
                .can_share_friendly_access(active_power, &occupant.owner_nation)
                .map_err(map_sim_error)?
        } else {
            false
        };
  ```
* **What's Wrong**: Under `design.md` §2.3.4 #3–#4, `execute_ground_action` must enforce all non-hidden structural preconditions in Phase 1 and return `GroundErrorCode::PreconditionFailed` with zero `WorldState` mutation, reserving `MoveFieldHq`'s defensive no-move + `apply_recon_sweep` fallback strictly for unseen non-friendly occupants (such as a capitulated unit hidden from `ValidationView`). Unlike `validate_move_unit_path` (`executor.rs:281-295`), `validate_move_field_hq_target` does not check whether the occupant belongs to an active same-side non-belligerent nation (which is always visible via `ValidationView::friendly_ground_unit_at`, e.g., pre-war `usa_infantry_1` on a UK-owned hex when UK moves `uk_hq_west`). Direct callers of `execute_ground_action` therefore receive `Ok(GroundActionOutcome::default())` and silently mutate `world.transient_reveals` instead of failing closed with `PreconditionFailed` and zero state mutation.
* **How to Fix**: Pass `active_side_id` into `validate_move_field_hq_target` and mirror `validate_move_unit_path`'s active same-side occupancy check: when `is_nation_active(world, &occupant.owner_nation)` and `side_id_for_nation(world, &occupant.owner_nation) == Some(active_side_id)` and `!can_share_friendly_access(active_power, &occupant.owner_nation)?`, return `Err(GroundError::new(GroundErrorCode::PreconditionFailed, ...))` with zero mutation. Reserve `blocked_by_non_friendly_occupant` strictly for unseen non-friendly occupants.
* **Tests to Add**: Add a zero-mutation regression test in `crates/ground_and_supply/tests/ground_execution.rs` calling `execute_ground_action` directly for `MoveFieldHq` onto a UK-owned hex occupied by a pre-war same-side non-belligerent unit, asserting `GroundErrorCode::PreconditionFailed` and unchanged `WorldStateHash`.

### [🟡 Major] CODE-004: Untested Reachable Phase 1 Error Branches in `run_land_turn_transition`
* **Location**: `crates/ground_and_supply/src/turn_lifecycle.rs:124-169` (`validate_turn_transition_cursor`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
    if world.turn_meta().victor.is_some() {
        return Err(GroundError::new(
            GroundErrorCode::PreconditionFailed,
            "cannot transition turn after a campaign victor is declared",
        ));
    }
  ```
  ```rust
    if next.turn != current_turn {
        let expected_next_turn = current_turn.checked_add(1).ok_or_else(|| {
            GroundError::new(
                GroundErrorCode::IntegerOverflow,
                "current turn counter overflowed u32::MAX",
            )
        })?;
        if next.turn != expected_next_turn {
            return Err(GroundError::new(
                GroundErrorCode::PreconditionFailed,
                "target turn must equal current turn or current turn + 1",
            ));
        }
    }
  ```
* **What's Wrong**: `run_land_turn_transition` (a public lifecycle entry point reused verbatim by downstream Cut 11 `turn_engine`) has three reachable Phase 1 validation guards in `validate_turn_transition_cursor` with zero test coverage across `TargetTestFiles`: (1) post-victory rejection when `world.turn_meta().victor.is_some()` (lines 124–129), (2) skipped or backward turn jumps where `next.turn != current_turn && next.turn != current_turn + 1` (lines 145–158), and (3) unknown `next.active_power` (lines 160–169). Existing coverage in `tests/calendar_and_weather.rs` exercises only `turn == 0`, `turn > max_rounds`, capitulated power, and mismatched side.
* **How to Fix**: Keep the guards as implemented and verify them directly with zero-mutation regression tests so downstream `turn_engine` integration cannot silently regress any Phase 1 rejection invariant.
* **Tests to Add**: Extend `crates/ground_and_supply/tests/calendar_and_weather.rs` with zero-mutation cases for `run_land_turn_transition` covering a post-victory `WorldState`, a skipped round (`turn: 1 -> 3` with `max_rounds >= 5`), a backward round (`turn: 2 -> 1`), and an unknown `MajorPowerId`, asserting `GroundErrorCode::PreconditionFailed` and unchanged `WorldStateHash`.

### [🟡 Major] CODE-005: Untested `ReassignCommand` Entity Variants, Friendly-Occupied `MoveFieldHq`, and Direct-Executor Precondition Branches
* **Location**: `crates/ground_and_supply/src/validator.rs:510-555` (`validate_reassign_command`), `crates/ground_and_supply/src/executor.rs:236-347, 818-1117` (`validate_move_unit_path`, `execute_attack_hex`, `execute_entrench_unit`, `validate_move_field_hq_target`, `execute_reassign_command`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
    let target_owner = match target {
        CommandableEntityRef::GroundUnit { id } => {
            view.friendly_ground_unit(id).map(|unit| unit.owner_nation)
        }
        CommandableEntityRef::PortShip { id } => {
            view.friendly_port_ship(id).map(|ship| ship.owner_nation)
        }
        CommandableEntityRef::TaskForce { id } => view
            .friendly_task_force(id)
            .map(|task_force| task_force.owner_nation),
        CommandableEntityRef::AirWing { id } => view
            .friendly_air_wing(id)
            .map(|air_wing| air_wing.owner_nation),
    }
  ```
* **What's Wrong**:
  1. `GroundAction::ReassignCommand` is tested solely with `CommandableEntityRef::GroundUnit` targeting a `TheaterBranchCommand`; the `PortShip`, `TaskForce`, and `AirWing` match arms (`validator.rs:514-523`, `executor.rs:1066-1081`), `FieldHq` destination acceptance (`validator.rs:549`, `executor.rs:1110`), and unknown destination command-node rejection (`validator.rs:533-540`, `executor.rs:1097-1106`) are never executed in tests.
  2. `MoveFieldHq` onto a hex occupied by a friendly-access ground unit (`validator.rs:198-204`, `executor.rs:1007-1025`) is explicitly permitted by `design.md` §2.3.4 #3–#4, yet every passing `MoveFieldHq` test targets an unoccupied hex.
  3. Because `execute_ground_action` enforces its own Phase 1 precondition checks independently of `GroundActionValidator`, multiple direct-executor rejection paths in `executor.rs` (`validate_move_unit_path` lines 236–347, `execute_attack_hex` lines 818–869, `execute_entrench_unit` lines 899–910, and `validate_move_field_hq_target` lines 929–1005) are bypassed whenever tests route through `GroundActionValidator` and lack direct test coverage.
* **How to Fix**: Add table-driven coverage directly exercising each untested `GroundActionValidator` and `execute_ground_action` branch while asserting exact error codes and zero state mutation on failures.
* **Tests to Add**: Add table-driven tests in `crates/ground_and_supply/tests/validation_and_costs.rs` and `crates/ground_and_supply/tests/ground_execution.rs` covering (a) `ReassignCommand` for `GroundUnit`, `PortShip`, `TaskForce`, and `AirWing`, `FieldHq` destination acceptance, and unknown destination rejection; (b) `MoveFieldHq` succeeding onto a friendly-access-occupied hex; and (c) direct zero-mutation `execute_ground_action` precondition rejections across `MoveUnit` (empty/duplicate/same-side occupancy/MP/fuel), `AttackHex` (bounds/sea/adjacency/fuel), `EntrenchUnit` (`MAX_ENTRENCHMENT` and `0` MP), `MoveFieldHq` (range/kind/wrong power/non-friendly owner), and `ReassignCommand`.

### [🟡 Major] CODE-006: Incomplete Public Function Doc Comments on `move_fuel_cost` and `attack_fuel_cost`
* **Location**: `crates/ground_and_supply/src/movement.rs:223-242` (`move_fuel_cost`, `attack_fuel_cost`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Computes deterministic mechanized fuel consumption for spending `mp_spent` out of `max_mp`.
  pub fn move_fuel_cost(fuel_use: u16, mp_spent: u8, max_mp: u8) -> i64 {
  ```
  ```rust
  /// Computes deterministic mechanized fuel consumption for a ground combat attack.
  pub fn attack_fuel_cost(fuel_use: u16) -> i64 {
  ```
* **What's Wrong**: Under `AGENTS.md` ("For a public class or function, the doc comment says what it does and what a caller must know: inputs, result, and errors raised"), neither doc comment explains the `fuel_use` parameter or the exact return semantics: `move_fuel_cost` omits the `0` return when `fuel_use == 0` or `mp_spent == 0`, the `max_mp == 0` fallback (`fuel_use`), and ceiling-proportional rounding, while `attack_fuel_cost` omits ceiling half-rounding `(fuel_use + 1) / 2` and `0` when `fuel_use == 0`.
* **How to Fix**: Expand both doc comments in `crates/ground_and_supply/src/movement.rs` to state the `fuel_use` input contract, the non-negative `i64` fuel cost formula, and the zero/boundary cases (`fuel_use == 0`, `mp_spent == 0`, `max_mp == 0`).
* **Tests to Add**: None (documentation contract fix only; verify `cargo doc --no-deps -p ground_and_supply` builds cleanly).

### [🟡 Major] CODE-007: `resolve_ground_combat` Doc Comment Omits Input and Result Contracts
* **Location**: `crates/ground_and_supply/src/combat.rs:1180-1190` (`resolve_ground_combat`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Shared seeded ground combat kernel resolving deliberate `AttackHex`, `SurpriseEncounter`
  /// ambushes, and Cut 10 `AmphibiousAssault` with two-phase read-then-commit atomicity.
  ///
  /// # Errors
  ///
  /// Returns [`GroundErrorCode::PreconditionFailed`], [`GroundErrorCode::IntegerOverflow`], or
  /// [`GroundErrorCode::SimCoreError`] with zero `WorldState` mutation on invalid preconditions.
  pub fn resolve_ground_combat(
      world: &mut WorldState,
      request: &GroundCombatRequest,
  ) -> Result<GroundActionOutcome, GroundError> {
  ```
* **What's Wrong**: Under `AGENTS.md`, public functions must document what callers need to know about inputs, results, and errors. Although `resolve_ground_combat` is a primary cross-cut entry point shared with Cut 10 `naval_and_air_ops`, its doc comment documents only `# Errors` and omits the `world` and `request` (`GroundCombatRequest`) preconditions/flags, how `world` is mutated upon success, and what `GroundActionOutcome` contains (emitted `HexCaptured` events and `RawCombatReport`).
* **How to Fix**: Expand the doc comment on `resolve_ground_combat` in `crates/ground_and_supply/src/combat.rs` to document `world` mutation expectations, `request` fields/constraints, and the returned `GroundActionOutcome`.
* **Tests to Add**: None (documentation contract fix only).

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-008` | `crates/ground_and_supply/src/executor.rs:331-341` (`validate_move_unit_path`, `plan_move_unit`, `execute_attack_hex`, `validate_move_field_hq_target`) | The same 11-line active-power fuel stockpile lookup and `PreconditionFailed` mapping is repeated in `validate_move_unit_path` (331–341), `plan_move_unit` (627–637), and `execute_attack_hex` (853–863) (plus `deduct_power_fuel` at 176–186); `validate_move_unit_path` (123 lines), `plan_move_unit` (108 lines), and `validate_move_field_hq_target` (105 lines) exceed single-screen length. | Extract a private `power_fuel_stockpile(world, power) -> Result<i64, GroundError>` helper and optionally split step/target sub-checks in those three functions into focused helpers. |
| `CODE-009` | `crates/ground_and_supply/src/movement.rs:32-36` (`direction_between_coords`), `crates/ground_and_supply/src/supply.rs:232` (`slot_ref`) | Uses abbreviated identifiers `coords` (in `direction_between_coords`, whereas its body uses `from_coordinate`/`to_coordinate`) and `slot_ref` contrary to `AGENTS.md`'s no-abbreviations rule. | Rename `direction_between_coords` to `direction_between_coordinates` and `slot_ref` to `group_slot` (or `slot_reference`). |

---

### Pre-Existing (Untouched, Non-Blocking)

#### [PRE-EXISTING] [🟡 Major] Workspace `serde_json` Minimum Version `1.0.154` Permits Releases With Published RustSec Advisories
* **Location**: `Cargo.toml:13` (`[workspace.dependencies].serde_json`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```toml
  [workspace.dependencies]
  serde = { version = "1.0.229", features = ["derive"] }
  serde_json = "1.0.154"
  ```
* **What's Wrong**: Untouched brownfield line `Cargo.toml:13` pins `serde_json = "1.0.154"`, which permits resolving versions `< 1.0.157` affected by three published RustSec advisories (`RUSTSEC-2026-0650` recursion-limit bypass DoS in `Value` parsing with nested `"$serde_json::private::RawValue"`, `RUSTSEC-2026-0649` skipped validation deserializing `RawValue` from `Map`, and `RUSTSEC-2026-0659` non-UTF-8 error/UB on `bool` map keys starting with non-ASCII bytes). Excluded from Cut 4 counts and verdict because `crates/ground_and_supply` does not depend on `serde_json` in production dependencies and line 13 predates this cut.
* **How to Fix**: Raise `[workspace.dependencies].serde_json` in root `Cargo.toml` to `"1.0.157"` (or later) and refresh `Cargo.lock` via `cargo update -p serde_json` in a dedicated workspace dependency bump.

---

## 3. Recommended Action Plan

1. **Priority 1 — Resolve Blocker (`CODE-001`)**:
   * Update `evaluate_occupied_move_step` in `crates/ground_and_supply/src/executor.rs` to require `resolve_active_controller(world, &occupant.owner_nation).is_ok()` before entering `plan_hostile_surprise_encounter`, falling through to `MoveUnitDisposition::NonHostileHalt` when an unseen occupant belongs to a minor whose controlling major power has capitulated.
   * Add a `CINV-2` regression test in `crates/ground_and_supply/tests/ground_execution.rs`.
2. **Priority 2 — Fix Major Correctness, Test Coverage, and Contract Documentation Gaps (`CODE-002` through `CODE-007`)**:
   * Align `validate_attack_hex` (`validator.rs`) to reject spotted defenders whose controlling major power is absent or capitulated with `ValidationErrorCode::RuleViolation` (`CODE-002`).
   * Reject active same-side non-belligerent occupants in `validate_move_field_hq_target` (`executor.rs`) with `GroundErrorCode::PreconditionFailed` and zero mutation (`CODE-003`).
   * Add missing Phase 1 rejection tests for `run_land_turn_transition` (`CODE-004`) and table-driven tests covering all four `ReassignCommand` entity variants, `FieldHq` reassignment targets, friendly-occupied `MoveFieldHq`, and direct `execute_ground_action` precondition guards (`CODE-005`).
   * Complete public doc comments on `move_fuel_cost`, `attack_fuel_cost`, and `resolve_ground_combat` (`CODE-006`, `CODE-007`).
3. **Priority 3 — Maintainability & Naming Polish (`CODE-008`, `CODE-009`)**:
   * Extract `power_fuel_stockpile` (and optionally split the three ~105–123-line helpers) in `executor.rs`, and rename `direction_between_coords` / `slot_ref` to unabbreviated names.
4. **Non-Blocking Workspace Maintenance (`PRE-EXISTING`)**:
   * Schedule a workspace-level bump of `serde_json` in root `Cargo.toml` to `>= 1.0.157` (`cargo update -p serde_json`) to clear `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`, and `RUSTSEC-2026-0659`.
