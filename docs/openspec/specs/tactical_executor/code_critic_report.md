---
sdd_report_id: CCR-tactical_executor
sdd_subsystem_id: tactical_executor
sdd_status: OK
sdd_code_verdict: APPROVED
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
  - .gitattributes
  - Cargo.toml
  - crates/tactical_executor/Cargo.toml
  - crates/tactical_executor/src/base64.rs
  - crates/tactical_executor/src/bin/open_hex_stdio_host.rs
  - crates/tactical_executor/src/dto.rs
  - crates/tactical_executor/src/dto/execution.rs
  - crates/tactical_executor/src/dto/plans.rs
  - crates/tactical_executor/src/dto/seed.rs
  - crates/tactical_executor/src/dto/transport.rs
  - crates/tactical_executor/src/error.rs
  - crates/tactical_executor/src/executor.rs
  - crates/tactical_executor/src/executor/air_phase.rs
  - crates/tactical_executor/src/executor/ground_phase.rs
  - crates/tactical_executor/src/executor/hq_phase.rs
  - crates/tactical_executor/src/executor/naval_phase.rs
  - crates/tactical_executor/src/host.rs
  - crates/tactical_executor/src/host/stdio.rs
  - crates/tactical_executor/src/lib.rs
  - crates/tactical_executor/src/pathfinding.rs
  - crates/tactical_executor/src/pathfinding/land.rs
  - crates/tactical_executor/src/pathfinding/sea.rs
  - crates/tactical_executor/src/pathfinding/spatial_index.rs
  - crates/tactical_executor/src/protocol_abi.rs
  - crates/tactical_executor/src/stage2.rs
  - crates/tactical_executor/src/validation.rs
  - crates/tactical_executor/src/validation/air.rs
  - crates/tactical_executor/src/validation/ground.rs
  - crates/tactical_executor/src/validation/naval.rs
  - crates/xtask/Cargo.toml
  - crates/xtask/src/filesystem.rs
  - crates/xtask/src/lib.rs
  - crates/xtask/src/main.rs
iteration: 1
---

# Code Critic Swarm Report: `tactical_executor` (Iteration 1)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`0` Blocker, `14` Major, `4` Nit)
* **Swarm Status**: `OK` (`5` dispatched critics completed with zero dropouts; `2` GenAI/prompt lenses pruned upstream as `FAST_PASS`)
* **Context Compaction & Audit Cleanliness**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: All `33/33` `TargetProductionFiles` were audited end-to-end in `full` mode by every dispatched critic with `compacted: false`.
* **Overview**: All 33 production files and 12 test files for Cut 5 (`tactical_executor` and `xtask` dual-target codegen) implement genuine, deterministic, panic-free Rust logic adhering to `docs/openspec/specs/tactical_executor/design.md` with zero mock traps, zero runtime crashes or unbounded loops, and zero `🔴 Blocker` defects. The 14 `🟡 Major` findings fall into three categories:
  1. **Behavior & Security Hardening (`3` Major)**: Phase A `execute_air_phase` dispatches `RebaseAirWing` for already-acted air wings (`CODE-001`, independently identified by `general` and `authenticity`), `crates/xtask/src/lib.rs` skips `out_dir` symlink/reparse validation during `check_generated_from_bundle` (`CODE-002`), and workspace `Cargo.toml` pins `serde_json = "1.0.154"` which is covered by three published RustSec advisories on unused code paths (`CODE-003`).
  2. **Test Coverage Gaps (`3` Major)**: Ownership checks across air, naval, and `RelocateFieldHq` plus naval `RepeatPriorPlan` (`CODE-004`), Phase C post-`MoveUnit` follow-up `AttackHex` (`CODE-005`), and Step-2 multi-turn convoy approach fallback (`CODE-006`) lack direct test assertions in `TargetTestFiles`.
  3. **Repository Readability & Layout Rules (`8` Major, `3` Nit)**: Multi-screen functions, duplicated action/fallback/error helpers, and abbreviated local variable names (`dist`/`dists`, `tf_status`, `child_iter`) breaching `AGENTS.md` (`CODE-007`–`CODE-014`, `CODE-016`–`CODE-018`), plus one minor doc-comment inaccuracy on `EngineTransportErrorCode::ScenarioLoadFailed` (`CODE-015`).

### Lens Coverage Summary

| Critic Lens | Dispatch Mode | Compaction | Findings (After Dedup) | Status |
| :--- | :--- | :--- | :--- | :--- |
| `authenticity` (`sdd_egm_code_auditor_authenticity`) | Dispatched (`full`, 33 prod + 12 test files) | `false` | 3 Major (+1 merged into `CODE-001`), 1 Nit | Completed |
| `security` (`sdd_egm_code_auditor_security`) | Dispatched (`full`, 33 prod files) | `false` | 2 Major | Completed |
| `runtime_resilience` (`sdd_egm_code_auditor_runtime_resilience`) | Dispatched (`full`, 33 prod files) | `false` | 0 | `🟢 PASS` |
| `general` (`sdd_egm_code_auditor_general`) | Dispatched (`full`, 33 prod files) | `false` | 1 Major (merged into `CODE-001`) | Completed |
| `contract_readability` (`sdd_egm_code_auditor_contract_readability`) | Dispatched (`full`, 33 prod files) | `false` | 8 Major, 3 Nit | Completed |
| `agentic_security` (`sdd_egm_code_auditor_agentic_security`) | Pruned (`Eval Scope: None`, 0 prompt files) | N/A | 0 | `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` |
| `prompt_governance` (`sdd_egm_code_auditor_prompt_governance`) | Pruned (`Eval Scope: None`, 0 prompt files) | N/A | 0 | `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` |

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🟡 Major | `general / authenticity` | `crates/tactical_executor/src/executor/air_phase.rs:34-49` (`execute_air_phase`) | Phase A dispatches RebaseAirWing for already-acted air wings |
| `CODE-002` | 🟡 Major | `security` | `crates/xtask/src/lib.rs:795-819` (`check_generated_from_bundle`) | xtask check_generated_from_bundle skips symlink validation on out_dir |
| `CODE-003` | 🟡 Major | `security` | `Cargo.toml:13` (`[workspace.dependencies].serde_json`) | Workspace pins serde_json 1.0.154 with published RustSec advisories |
| `CODE-004` | 🟡 Major | `authenticity` | `crates/tactical_executor/src/validation/air.rs:53-62`, `naval.rs:90-127`, `ground.rs:116-124`, `validation.rs:465-476` | Air, naval, HQ ownership and naval RepeatPriorPlan lack tests |
| `CODE-005` | 🟡 Major | `authenticity` | `crates/tactical_executor/src/executor/ground_phase.rs:610-640` (`execute_single_ground_unit`) | Post-MoveUnit follow-up AttackHex branch has no test coverage |
| `CODE-006` | 🟡 Major | `authenticity` | `crates/tactical_executor/src/pathfinding/sea.rs:446-486` (`find_convoy_approach_path_indexed`) | Step-2 multi-turn convoy approach fallback has no test coverage |
| `CODE-007` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/host.rs:368-613` (`handle_request`, `error_response`; `host/stdio.rs:34-46`) | handle_request is overlong and duplicates Stage 2 delta and error helpers |
| `CODE-008` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/executor/ground_phase.rs:475-795` (`execute_single_ground_unit`, `execute_ground_phase`) | Phase C ground functions exceed single-screen length and repeat dispatch blocks |
| `CODE-009` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/validation.rs:171-479` (`validate_root_scope_and_subtree`, `resolve_air_domain`, `resolve_naval_domain`) | validate_root_scope_and_subtree is overlong and domain fallback helpers duplicate logic |
| `CODE-010` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/executor/naval_phase.rs:404-577` (`execute_naval_phase`) | execute_naval_phase mission dispatcher exceeds single-screen readability |
| `CODE-011` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/validation/naval.rs:207-498` (`sanitize_assemble_fleet`, `sanitize_task_force_mission`) | Naval sanitization functions are overlong and repeat entity claim checks |
| `CODE-012` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/pathfinding/sea.rs:303-487` (`find_bounded_sea_path_indexed`, `find_convoy_approach_path_indexed`) | find_convoy_approach_path_indexed is overlong and sea.rs uses abbreviated distance names |
| `CODE-013` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/pathfinding/land.rs:305-329` (`find_bounded_land_path_indexed`) | land.rs uses three abbreviated distance local variable names |
| `CODE-014` | 🟡 Major | `contract_readability` | `crates/tactical_executor/src/executor/hq_phase.rs:81-116` (`select_best_field_hq_candidate`) | hq_phase.rs uses three abbreviated distance local variable names |
| `CODE-015` | 🟢 Nit | `authenticity` | `crates/tactical_executor/src/dto/transport.rs:119-120` (`EngineTransportErrorCode::ScenarioLoadFailed`) | ScenarioLoadFailed doc comment overclaims engine initialization failure mapping |
| `CODE-016` | 🟢 Nit | `contract_readability` | `crates/tactical_executor/src/executor/naval_phase.rs:73,187` (`approach_adjacent_and_check_ready`, `execute_convoy_mission`) | naval_phase.rs abbreviates task_force_status as tf_status |
| `CODE-017` | 🟢 Nit | `contract_readability` | `crates/xtask/src/filesystem.rs:283` (`collect_managed_entries`) | xtask filesystem.rs abbreviates child_entries as child_iter |
| `CODE-018` | 🟢 Nit | `contract_readability` | `crates/xtask/src/lib.rs:1004-1007` (`tests`) | Inline tests module in xtask lib.rs lacks doc comment |

---

### [🟡 Major] CODE-001: Phase A Dispatches `RebaseAirWing` for Already-Acted Air Wings
* **Location**: `crates/tactical_executor/src/executor/air_phase.rs:34-49` (`execute_air_phase`)
* **Contributing Lenses**: `general / authenticity`
* **Verbatim Evidence**:
  ```rust
        let Some((current_airfield, mut has_acted)) = wing_snapshot else {
            continue;
        };

        if let Some(rebase_hex) = directive.rebase_to_airfield
            && rebase_hex != current_airfield
        {
  ```
* **What's Wrong**: When a subtree `AirWing` already has `has_acted == true` (for instance, from an earlier `ApplyAction` or earlier `ExecuteTheaterPlan` call in the same turn) and receives an `AirWingObjective` whose `rebase_to_airfield` is `Some(B)` with `B != current_airfield`, `execute_air_phase` does not check `!has_acted` before dispatching `NavalAirAction::RebaseAirWing`. Because `ReferenceNavalAirValidator::validate_rebase_air` rejects already-acted wings with `ValidationErrorCode::AlreadyActed`, `try_validate_and_apply` logs a spurious `DegradedObjectiveNote` (`ValidationRejected`, or `DomainNotSupported` on a ground-only engine). By contrast, non-rebasing air directives skip already-acted wings cleanly at line 66 (`if !has_acted`), and Phases B (`naval_phase.rs:82,145,196`) and C (`ground_phase.rs:139,491`) consistently skip already-acted entities before dispatching actions.
* **How to Fix**: Add an early readiness guard immediately after unpacking `wing_snapshot` (`if has_acted { continue; }`) before evaluating `directive.rebase_to_airfield`, while keeping the post-rebase `active_fow_view()` refresh and `!has_acted` gate before `SetAirDirective` for ready wings.
* **Tests to Add**: Add a Phase A test in `crates/tactical_executor/tests/naval_air_execution.rs` where an `AirWing` has already acted (`has_acted == true`) and receives a rebasing `AirWingObjective`, asserting zero actions applied and zero spurious `ValidationRejected` degraded notes.

### [🟡 Major] CODE-002: Missing Symlink / Reparse-Point Validation on `out_dir` in `check_generated_from_bundle`
* **Location**: `crates/xtask/src/lib.rs:795-819` (`check_generated_from_bundle`, called by `check_generated` and `check_all_targets`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```rust
      let normalized_out_dir = normalize_path_for_lstat(out_dir);
      let mut actual_entries = BTreeMap::new();

      for subdirectory in MANAGED_SUBDIRS {
          let dir_path = normalized_out_dir.join(subdirectory);
  ```
* **What's Wrong**: Although `check_generated_from_bundle` calls `normalize_path_for_lstat(out_dir)` to prepare the path for non-dereferencing metadata inspection, it never calls `fs::symlink_metadata(&normalized_out_dir)` before joining `MANAGED_SUBDIRS` (`schemas`, `ts`). Calling `fs::symlink_metadata(&normalized_out_dir.join(subdirectory))` transparently dereferences `normalized_out_dir` on both Unix and Windows. Unlike `write_generated` (`validate_out_dir_for_write`) and `check_rust_protocol_abi` (`inspect_rust_abi_for_check`), `check_generated` and `check_all_targets` silently follow a symbolic link or Windows NTFS junction at `out_dir` and can fail open (exiting `0`) if the symlink target contains matching generated trees.
* **How to Fix**: Call `fs::symlink_metadata(&normalized_out_dir)` at the start of `check_generated_from_bundle`; when `Ok(metadata)` satisfies `is_symlink_or_reparse(&metadata)`, return `Err(XtaskError::SymlinkRejected { path: normalized_out_dir })`, while keeping `ErrorKind::NotFound` mapped to missing-file drift reporting.
* **Tests to Add**: Add a symlink / Windows NTFS junction policy test in `crates/xtask/tests/tactical_executor_codegen.rs` verifying that `check_generated` and `check_all_targets` return `XtaskError::SymlinkRejected` when `out_dir` itself is a symlink or junction pointing to a valid generated directory.

### [🟡 Major] CODE-003: Vulnerable `serde_json` Dependency Version (`1.0.154`) Affected by Published RustSec Advisories
* **Location**: `Cargo.toml:13` (`[workspace.dependencies].serde_json`, inherited by `crates/tactical_executor/Cargo.toml:19` and `crates/xtask/Cargo.toml:14`, locked at `1.0.154` in `Cargo.lock:594`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```toml
  serde = { version = "1.0.229", features = ["derive"] }
  serde_json = "1.0.154"
  toml = "1.2.3"
  ```
* **What's Wrong**: The pinned and locked `serde_json` version `1.0.154` is covered by three published RustSec advisories:
  1. **RUSTSEC-2026-0650** (`>=1.0.29, <1.0.157`, fixed in `1.0.157`): Stack-overflow DoS when parsing `serde_json::Value` from untrusted JSON with the `raw_value` feature enabled via nested `$serde_json::private::RawValue` payloads bypassing the 128-level nesting limit.
  2. **RUSTSEC-2026-0649** (`>=1.0.131, <1.0.157`, fixed in `1.0.157`): Deserializing `serde_json::value::RawValue` from `serde_json::Map<String, Value>` skips JSON validation, enabling structural injection on re-serialization (`raw_value` feature).
  3. **RUSTSEC-2026-0659** (`>=1.0.105, <1.0.156`, fixed in `1.0.156`): Deserializing JSON text directly into a map with a `bool` key type triggers undefined behavior / invalid UTF-8 error formatting on non-ASCII keys (default features).

  Severity is capped at `🟡 Major` because none of the workspace crates enable `serde_json/raw_value`, deserialize untrusted JSON into `serde_json::Value`/`RawValue`, or deserialize into `bool`-keyed maps.
* **How to Fix**: Upgrade `[workspace.dependencies].serde_json` in `Cargo.toml` to `"1.0.157"` (or newer patched `1.0.x`), refresh `Cargo.lock` via `cargo update -p serde_json`, and update version notes referencing `1.0.154`.
* **Tests to Add**: Run full workspace tests (`cargo test`), `cargo clippy`, and `cargo test --target wasm32-unknown-unknown -p tactical_executor --test wasm_parity` after upgrading to confirm wire parity.

### [🟡 Major] CODE-004: Untested Entity-Ownership Validation Branches for Air, Naval, and `RelocateFieldHq` (`INV-4`) plus Naval `RepeatPriorPlan`
* **Location**: `crates/tactical_executor/src/validation/air.rs:53-62` (`validate_air_wing_objective`), `crates/tactical_executor/src/validation/naval.rs:90-127` (`require_subtree_task_force`, `require_subtree_ground_unit`), `crates/tactical_executor/src/validation/ground.rs:116-124` (`validate_field_hq_objective`), `crates/tactical_executor/src/validation.rs:465-476` (`resolve_naval_domain`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
      if !is_nation_controlled_by_power(view, &wing.owner_nation, active_power) {
          return Err(DegradedObjectiveReason::ForeignOwner);
      }
      if !subtree_nodes.contains(&wing.command_node_id) {
          return Err(DegradedObjectiveReason::OutOfSubtree);
  ```
* **What's Wrong**: `INV-4` (`CINV-6`) mandates uniform Rust-side subtree ownership enforcement across ground, air, and naval plans. In `crates/tactical_executor/tests/plan_validation.rs`, `EntityNotFound`/`ForeignOwner`/`OutOfSubtree` checks are exercised on `GroundObjective::assigned_units`, but have zero test coverage on:
  1. `AirDirectivePlan` (`plan_validation.rs:1080-1208` only references in-subtree `uk_air_wing_1`/`uk_air_wing_2`).
  2. `NavalObjective` task forces and naval ground units (`plan_validation.rs:1213-1459` only references UK `uk_theater_west` entities).
  3. `GroundObjective::RelocateFieldHq` (`ForeignOwner`, non-`FieldHq` node kind, and `OutOfSubtree` are untested in `plan_validation.rs:868-1075`).
  4. `resolve_naval_domain`'s `RepeatPriorPlan` replay branch (`validation.rs:465-476`), since all `RepeatPriorPlan` tests in `plan_validation.rs:1597-1759` leave current or prior `naval` as `None`.
* **How to Fix**: No production logic change is required unless testing uncovers a bug; close the test coverage gap so removing any of these ownership or fallback checks fails CI immediately.
* **Tests to Add**: Add table-driven negative ownership tests in `crates/tactical_executor/tests/plan_validation.rs` covering `EntityNotFound`, `ForeignOwner`, and `OutOfSubtree` for `AirWingObjective`, `NavalObjective` (task force, embark/disembark ground unit, and `AssembleFleet` ships), and `RelocateFieldHq` (including non-`FieldHq` `InvalidSpatialTarget`), plus a domain-isolated `RepeatPriorPlan` test exercising naval prior-plan replay with `from_prior_plan: true`.

### [🟡 Major] CODE-005: Untested Post-`MoveUnit` Follow-Up `AttackHex` Branch in Phase C Live Ground Execution
* **Location**: `crates/tactical_executor/src/executor/ground_phase.rs:610-640` (`execute_single_ground_unit`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
              AttackSelection::Selected(followup_target) => {
                  let attack_action = TurnAction::Ground {
                      action: GroundAction::AttackHex {
                          attacker_id: unit_id.clone(),
                          target_hex: followup_target,
  ```
* **What's Wrong**: `design.md` §2.3.3 Phase C requires re-reading live FoW state after any committed `MoveUnit` and evaluating a legal follow-up `AttackHex` when the moved unit still exists and `!unit.has_acted`. In `crates/tactical_executor/tests/ground_execution.rs`, `executor_performs_post_move_entrench_followup_when_unit_still_ready` tests only post-move `EntrenchUnit`, while `executor_adapts_live_without_rollback_after_unseen_fow_contact` and `executor_executes_adjacent_attackers_before_rear_movers` never assert that a moved unit commits a follow-up `AttackHex`. Deleting lines 610–640 in `ground_phase.rs` would leave the entire test suite green.
* **How to Fix**: Keep the post-move attack logic intact and add dedicated integration test coverage exercising it end-to-end.
* **Tests to Add**: Add an integration test in `crates/tactical_executor/tests/ground_execution.rs` where a ready ground unit starts at distance 2+ from a spotted enemy, commits `MoveUnit` adjacent to that enemy (leaving `!has_acted`), and asserts both the committed `MoveUnit` and follow-up `AttackHex` in `response.applied_actions` (covering `Offensive`/`Balanced` and `Defensive` blocking follow-up behavior).

### [🟡 Major] CODE-006: Untested Step-2 Multi-Turn Convoy Approach Fallback in `find_convoy_approach_path_indexed`
* **Location**: `crates/tactical_executor/src/pathfinding/sea.rs:446-486` (`find_convoy_approach_path_indexed`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
      let (_, target_coord) = nearest_route_hex?;
      find_bounded_sea_path_indexed(
          view,
          scenario,
          spatial_index,
          backward_cache,
          task_force_id,
          target_coord,
          SeaGoalMode::ExactHex,
  ```
* **What's Wrong**: Per `design.md` §2.3.3 Phase B (`ConvoyMission`), when an off-route `Raid`/`Escort` task force cannot directly reach any unblocked on-route sea hex within its current `movement_points_remaining` frontier (Step 1), Step 2 selects the unblocked route-zone sea hex minimizing `(hex_distance(task_force_hex, hex), hex_id)` and calls `find_bounded_sea_path(..., candidate, SeaGoalMode::ExactHex)` for partial-turn progress. In `crates/tactical_executor/tests/naval_air_execution.rs`, existing convoy tests either terminate in Step 1 (`sea.rs:441-443`) with a 6-MP task force 1 step away, or block every route hex so `nearest_route_hex` returns `None` at line 477. Replacing lines 446–486 with `None` would pass every test in `TargetTestFiles`.
* **How to Fix**: Keep the Step-2 multi-turn approach implementation intact and cover it with a dedicated integration test.
* **Tests to Add**: Add a test in `crates/tactical_executor/tests/naval_air_execution.rs` with a low-MP task force (e.g., 1 MP) more than 1 step from any unblocked on-route sea hex, asserting Phase B commits the partial-turn `MoveTaskForce` toward the canonical nearest unblocked route hex, omits `SetConvoyMission` while still off-route, and emits zero `UnreachableTarget` notes.

### [🟡 Major] CODE-007: Overlong `handle_request` Dispatcher and Duplicated Error/Delta Helpers
* **Location**: `crates/tactical_executor/src/host.rs:368-613` (`EngineTransportHost::handle_request`, `error_response`; also `crates/tactical_executor/src/host/stdio.rs:34-46`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
    pub fn handle_request(&mut self, request: EngineTransportRequest) -> EngineTransportResponse {
        match request {
            EngineTransportRequest::AbiVersion => EngineTransportResponse::AbiVersion {
                abi_version: PROTOCOL_ABI_VERSION.to_owned(),
            },
  ```
* **What's Wrong**:
  1. `EngineTransportHost::handle_request` is 246 lines long because 13 of 14 `EngineTransportRequest` variants are implemented inline rather than delegated to focused handler methods like `handle_init_match`, exceeding `AGENTS.md`'s single-screen function limit.
  2. The `GetStage2DeltaSummary` (lines 471–487) and `FinishStage2` (lines 497–514) arms duplicate the same `stage2_validation_view` + `active_fow_view` + `compute_stage2a_delta_summary` sequence.
  3. `host/stdio.rs`'s `static_error_response` (lines 34–46) copies `host.rs`'s `error_response` (lines 88–100), violating `AGENTS.md`'s shared-helper layout rule.
* **How to Fix**:
  1. Extract focused per-request handler methods on `EngineTransportHost` so `handle_request` acts as a concise dispatch table.
  2. Factor the shared Stage 2a delta lookup into a `compute_current_stage2a_delta` helper method.
  3. Share `pub(super) fn error_response` from `host.rs` with `host/stdio.rs` and remove `static_error_response`.

### [🟡 Major] CODE-008: Overlong Phase C Ground Functions and Repeated Action-Dispatch Blocks
* **Location**: `crates/tactical_executor/src/executor/ground_phase.rs:475-795` (`execute_single_ground_unit`, `execute_ground_phase`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
fn execute_single_ground_unit<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    request: &TacticalExecuteRequest,
    posture: OperationalPosture,
    unit_id: &UnitId,
    assignment: GroundUnitAssignment<'_>,
    emitted_unreachable_objectives: &mut BTreeSet<u32>,
) -> StepControl {
  ```
* **What's Wrong**:
  1. `execute_single_ground_unit` (189 lines) and `execute_ground_phase` (130 lines) exceed single-screen readability (`AGENTS.md` Layout).
  2. `execute_single_ground_unit` repeats the `AttackHex` construction and `try_validate_and_apply` dispatch block verbatim at lines 526–537 and 625–636, and `EntrenchUnit` dispatch is repeated between `entrench_eligible_units` (lines 178–188) and `execute_single_ground_unit` (lines 649–659).
* **How to Fix**:
  1. Extract `try_attack_adjacent` and `try_entrench_unit` helpers to eliminate repeated `AttackHex` and `EntrenchUnit` dispatch blocks.
  2. Extract combined-arms execution-order sorting out of `execute_ground_phase` into a dedicated helper function.

### [🟡 Major] CODE-009: Overlong `validate_root_scope_and_subtree` and Duplicated Domain Fallback Flow
* **Location**: `crates/tactical_executor/src/validation.rs:171-479` (`validate_root_scope_and_subtree`, `resolve_air_domain`, `resolve_naval_domain`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
fn validate_root_scope_and_subtree(
    view: &FowView,
    role_topology: &RoleTopology,
    request: &TacticalExecuteRequest,
) -> Result<BTreeSet<CommandNodeId>, TacticalError> {
  ```
* **What's Wrong**:
  1. `validate_root_scope_and_subtree` is 180 lines long, combining root power/side/role authorization (lines 176–280), theater ancestor cycle checking (lines 282–305), and `FieldHq` subtree discovery (lines 307–349) into one multi-screen function.
  2. `resolve_air_domain` (lines 400–438) and `resolve_naval_domain` (lines 441–479) duplicate the same 38-line current-vs-prior fallback resolution wrapper, violating `AGENTS.md`'s layout rules.
* **How to Fix**:
  1. Split `validate_root_scope_and_subtree` into `validate_root_authority`, `validate_theater_ancestors`, and `collect_subtree_field_hqs`.
  2. Factor a shared generic/closure-parameterized fallback resolver invoked by both `resolve_air_domain` and `resolve_naval_domain`.

### [🟡 Major] CODE-010: Overlong `execute_naval_phase` Mission Dispatcher
* **Location**: `crates/tactical_executor/src/executor/naval_phase.rs:404-577` (`execute_naval_phase`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
pub(super) fn execute_naval_phase<E: SimulationEngine>(
    context: &mut ExecutionContext,
    engine: &mut E,
    theater_command_id: &CommandNodeId,
    missions: &[NavalObjective],
    origins: &[ObjectiveOrigin],
) -> (StepControl, BTreeSet<UnitId>) {
  ```
* **What's Wrong**: `execute_naval_phase` is 174 lines long, mixing `AssembleFleet` partitioning and execution, task-force mission sorting, and inline `NavalStrike`/`ReturnToPort` approach-and-apply arms alongside helper calls for other mission variants, breaching `AGENTS.md`'s single-screen function rule.
* **How to Fix**: Extract `execute_assemble_fleets` and an `approach_and_apply_naval_action` helper (covering `NavalStrike` and `ReturnToPort`) so `execute_naval_phase` fits on one screen.

### [🟡 Major] CODE-011: Overlong Naval Sanitization Functions and Repeated Entity Claim Checks
* **Location**: `crates/tactical_executor/src/validation/naval.rs:207-498` (`sanitize_assemble_fleet`, `sanitize_task_force_mission`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
fn sanitize_task_force_mission(
    scope: &NavalValidationScope<'_>,
    claims: &mut NavalDedupClaims,
    mission: &NavalObjective,
) -> Result<NavalObjective, DegradedObjectiveReason> {
  ```
* **What's Wrong**:
  1. `sanitize_task_force_mission` (154 lines) and `sanitize_assemble_fleet` (136 lines) exceed single-screen readability (`AGENTS.md` Layout).
  2. `sanitize_task_force_mission` repeats the dual `claims.task_forces`/`claims.naval_units` check-and-insert block three times across `EmbarkUnit` (lines 442–446), `DisembarkUnit` (lines 455–459), and `AmphibiousLanding` (lines 468–472).
* **How to Fix**:
  1. Add a helper method on `NavalDedupClaims` to atomically check and claim `(task_force_id, unit_id)` pairs.
  2. Split `sanitize_assemble_fleet`'s spatial/owner validation and per-ship stripping into separate helper functions.

### [🟡 Major] CODE-012: Overlong `find_convoy_approach_path_indexed` and Three Abbreviated Distance Names in `sea.rs`
* **Location**: `crates/tactical_executor/src/pathfinding/sea.rs:303-487` (`find_bounded_sea_path_indexed`, `find_convoy_approach_path_indexed`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
pub(super) fn find_convoy_approach_path_indexed(
    view: &FowView,
    scenario: &StaticScenario,
    spatial_index: &FowSpatialIndex,
    backward_cache: &mut BTreeMap<SeaBackwardCacheKey, BTreeMap<HexId, u32>>,
    task_force_id: &TaskForceId,
    route_zones: &[SeaZoneId],
) -> Option<Vec<HexCoord>> {
  ```
* **What's Wrong**:
  1. `find_convoy_approach_path_indexed` is 128 lines long, combining Step 1 bounded frontier Dijkstra and Step 2 nearest unblocked route-zone hex scanning in a single function (`AGENTS.md` Layout).
  2. Three local variables abbreviate `distance`/`distances` (`backward_dists` at line 303, `start_hex_dist` at line 308, `candidate_hex_dist` at line 323), breaching `AGENTS.md`'s no-abbreviations naming rule.
* **How to Fix**:
  1. Split Step 1 (frontier Dijkstra) and Step 2 (nearest unblocked route-zone hex scan) into separate helper functions.
  2. Rename `backward_dists`, `start_hex_dist`, and `candidate_hex_dist` to `backward_distances`, `start_hex_distance`, and `candidate_hex_distance`.

### [🟡 Major] CODE-013: Three Abbreviated Distance Names in `land.rs`
* **Location**: `crates/tactical_executor/src/pathfinding/land.rs:305-329` (`find_bounded_land_path_indexed`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
    let backward_dists = backward_cache.entry(cache_key).or_insert_with(|| {
        compute_land_backward_dijkstra(view, &validation_view, scenario, goal, goal_hex)
    });

    let start_strategic = backward_dists.get(&start_hex).copied().unwrap_or(u32::MAX);
    let start_hex_dist = hex_distance(start_coord, goal);
  ```
* **What's Wrong**: Three local identifiers (`backward_dists` at line 305, `start_hex_dist` at line 310, and `candidate_hex_dist` at line 329) abbreviate `distance`/`distances`, breaching `AGENTS.md`'s no-abbreviations rule and contrasting with `distances` (line 197) and `hex_distance` (line 310).
* **How to Fix**: Rename `backward_dists`, `start_hex_dist`, and `candidate_hex_dist` to `backward_distances`, `start_hex_distance`, and `candidate_hex_distance`.

### [🟡 Major] CODE-014: Three Abbreviated Distance Names in `hq_phase.rs`
* **Location**: `crates/tactical_executor/src/executor/hq_phase.rs:81-116` (`select_best_field_hq_candidate`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
            let dist_current = hex_distance(current_coord, candidate_coord);
            if dist_current > u32::from(FIELD_HQ_MOVE_RANGE_HEXES) {
                continue;
            }
            let dist_target = hex_distance(candidate_coord, target_coord);
            if dist_target >= current_dist_to_target {
  ```
* **What's Wrong**: Three local identifiers (`current_dist_to_target` at line 81, `dist_current` at lines 91 and 116, and `dist_target` at lines 95 and 116) abbreviate `distance`, violating `AGENTS.md`'s no-abbreviations rule.
* **How to Fix**: Rename them to `current_distance_to_target`, `distance_to_current`, and `distance_to_target`.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-015` | `crates/tactical_executor/src/dto/transport.rs:119-120` (`EngineTransportErrorCode::ScenarioLoadFailed`) | Doc comment claims `ScenarioLoadFailed` covers engine initialization failures, whereas `EngineFactory::create_engine` errors map to `TacticalError` (`host.rs:56-61,354-357`). | Update the doc comment to "Scenario directory/archive loading or base64 decoding failed." |
| `CODE-016` | `crates/tactical_executor/src/executor/naval_phase.rs:73,187` (`approach_adjacent_and_check_ready`, `execute_convoy_mission`) | `tf_status` abbreviates `task_force_status`, breaching `AGENTS.md` naming rules. | Rename `tf_status` to `task_force_status`. |
| `CODE-017` | `crates/xtask/src/filesystem.rs:283` (`collect_managed_entries`) | `child_iter` abbreviates `child_entries`/`child_iterator`, breaching `AGENTS.md` naming rules. | Rename `child_iter` to `child_entries`. |
| `CODE-018` | `crates/xtask/src/lib.rs:1004-1007` (`tests`) | Inline `#[cfg(test)] mod tests` has no module doc comment (`AGENTS.md` Doc comments). | Add a one-line doc comment above `mod tests` summarizing what the unit tests check. |

---

## 3. Recommended Action Plan

1. **Fix Behavioral & Security Gaps First (`CODE-001`, `CODE-002`, `CODE-003`)**:
   * Guard `execute_air_phase` (`air_phase.rs:34-49`) with `if has_acted { continue; }` prior to `RebaseAirWing` and add a regression test.
   * Add `fs::symlink_metadata(&normalized_out_dir)` + `is_symlink_or_reparse` rejection to `check_generated_from_bundle` (`crates/xtask/src/lib.rs:795-819`) and add a symlink/junction test.
   * Bump `serde_json` from `1.0.154` to `1.0.157` (or latest patched `1.0.x`) in workspace `Cargo.toml` and refresh `Cargo.lock`.
2. **Close High-Value Test Coverage Gaps (`CODE-004`, `CODE-005`, `CODE-006`)**:
   * Add air/naval/`RelocateFieldHq` negative ownership tests and naval `RepeatPriorPlan` coverage in `plan_validation.rs`.
   * Add a post-`MoveUnit` follow-up `AttackHex` integration test in `ground_execution.rs`.
   * Add a multi-turn Step-2 convoy approach test in `naval_air_execution.rs`.
3. **Refactor Readability, Duplication & Naming Violations (`CODE-007`–`CODE-018`)**:
   * Decompose overlong functions and factor shared helpers in `host.rs`/`host/stdio.rs`, `ground_phase.rs`, `validation.rs`, `naval_phase.rs`, `validation/naval.rs`, and `pathfinding/sea.rs`.
   * Replace abbreviated identifiers (`backward_dists`, `*_dist*`, `tf_status`, `child_iter`), fix the `ScenarioLoadFailed` doc comment, and document `xtask/src/lib.rs`'s inline `tests` module.
