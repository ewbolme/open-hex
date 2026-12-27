---
sdd_report_id: CCR-fog_of_war
sdd_subsystem_id: fog_of_war
sdd_status: OK
sdd_code_verdict: CHANGES_REQUESTED
active_agents:
  - sdd_egm_code_auditor_authenticity#shard-1
  - sdd_egm_code_auditor_authenticity#shard-2
  - sdd_egm_code_auditor_security#shard-1
  - sdd_egm_code_auditor_security#shard-2
  - sdd_egm_code_auditor_runtime_resilience#shard-1
  - sdd_egm_code_auditor_runtime_resilience#shard-2
  - sdd_egm_code_auditor_general#shard-1
  - sdd_egm_code_auditor_general#shard-2
  - sdd_egm_code_auditor_contract_readability#shard-1
  - sdd_egm_code_auditor_contract_readability#shard-2
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - Cargo.toml
  - crates/fog_of_war/Cargo.toml
  - crates/fog_of_war/src/digest.rs
  - crates/fog_of_war/src/dto.rs
  - crates/fog_of_war/src/error.rs
  - crates/fog_of_war/src/events.rs
  - crates/fog_of_war/src/lib.rs
  - crates/fog_of_war/src/overflow_tests.rs
  - crates/fog_of_war/src/projection.rs
  - crates/fog_of_war/src/session.rs
  - crates/fog_of_war/src/testkit.rs
  - crates/fog_of_war/src/tracker.rs
  - crates/fog_of_war/src/validation.rs
  - crates/fog_of_war/src/visibility.rs
  - crates/scenario_schema/src/types/factions.rs
  - crates/scenario_schema/src/types/map.rs
  - crates/scenario_schema/src/types/mod.rs
  - crates/scenario_schema/src/types/oob.rs
  - crates/sim_core/src/lib.rs
  - crates/sim_core/src/math.rs
  - crates/sim_core/src/spatial.rs
  - crates/sim_core/src/state.rs
  - crates/sim_core/src/static_scenario.rs
  - crates/sim_core/src/types.rs
  - crates/xtask/Cargo.toml
  - crates/xtask/src/lib.rs
iteration: 1
---

# Code Critic Report: `fog_of_war` (Iteration 1)

## 1. Executive Summary

* **Verdict**: `CHANGES_REQUESTED` (`sdd_status: OK`)
* **Active Findings**: **1 `🔴 Blocker`**, **15 `🟡 Major`**, **5 `🟢 Nit`** (plus 3 non-blocking `[PRE-EXISTING]` observations on untouched brownfield code excluded from counts and verdict).
* **Core Security & FoW Isolation Posture**: Across all 26 production files (audited in `full` mode across 2 balanced shards), the core `fog_of_war` visibility derivation, allowlist projections, revision-digest isolation, Stage 2 freeze, live/replay observer gates, `sim_core`/`scenario_schema` brownfield extensions, and `xtask` 12-DTO codegen passed with **zero** Fog-of-War data leaks, **zero** exploitable injection/path-traversal/panic hazards, and **zero** stubs or test tampering.
* **Why `CHANGES_REQUESTED`**: One `🔴 Blocker` (`CODE-001`) was demonstrated in the feature-gated `testkit::ReferenceEngine` (`crates/fog_of_war/src/testkit.rs`): calling `CampaignAction::DeclareWar` against an unaligned minor or an aligned minor with a non-belligerent controller passes `ReferenceCampaignValidator::validate` and irreversibly mutates `WorldState` (`actor_nation.belligerent = true`) before failing on `target`, leaving `FowSession`/`FowTracker`/`Stage2ValidationView` caches desynchronized from `WorldState`.
* **Additional High-Priority Items**:
  * Three `🟡 Major` behavioral defects in `crates/fog_of_war/src/testkit.rs` (`CODE-002`, `CODE-003`, `CODE-004`): capitulated aligned minors accepted by `is_controlled_by_active_power`, `run_simulation_engine_conformance_suite` silently skipping `DomainNotSupported` assertions when optional fixture actions are `None`, and failed `ReferenceEngine` spawn helpers permanently advancing `WorldState::next_entity_seq` and `state_hash()`.
  * One `🟡 Major` workspace dependency advisory (`CODE-005`): `serde_json = "1.0.154"` in `Cargo.toml` is affected by three December 2026 RustSec advisories (`RUSTSEC-2026-0650`, `RUSTSEC-2026-0649`, `RUSTSEC-2026-0659`; vulnerable paths are not currently exercised in `fog_of_war`/`xtask`, fixed in `1.0.157`).
  * Three `🟡 Major` test-coverage gaps (`CODE-006`, `CODE-007`, `CODE-008`) across `visibility.rs` (`probe_hex_visible_for_side`), `validation.rs` (`ValidationView::Live`), `testkit.rs`, and `projection.rs` (`wrap_safe_i64`).
  * Eight `🟡 Major` `AGENTS.md` contract/readability findings (`CODE-009`–`CODE-016`): missing `# Errors`/parameter docs on `SimulationEngine`, abbreviated identifiers (`tf_count`, `vis`, `TheaterSubtreeRefs`/`subtree_refs`, `dest_*`), and oversized/duplicated functions in `digest.rs`, `projection.rs`, `testkit.rs`, and `overflow_tests.rs`.
* **Lens & Coverage Telemetry**:
  * **Dispatched & Completed (10/10, 0 dropouts)**: `authenticity` (`shard-1`, `shard-2`), `security` (`shard-1`, `shard-2`), `runtime_resilience` (`shard-1`, `shard-2`), `general` (`shard-1`, `shard-2`), `contract_readability` (`shard-1`, `shard-2`).
  * **Pre-Dispatch Pruned (2/2)**: `sdd_egm_code_auditor_agentic_security` and `sdd_egm_code_auditor_prompt_governance` recorded `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` declares `Eval Scope: None` and `TargetProductionFiles` contains zero prompt/agent blueprints).
  * **Context Compaction**: `CompactedAgents: []`, `UnknownCompactionAgents: []`.
  * **Clean Full-Audited Files**: All 26/26 files in `TargetProductionFiles` completed full-file inspection across all active lenses with explicit `compacted: false`.

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | `🔴 Blocker` | `general / authenticity` | `crates/fog_of_war/src/testkit.rs:453-473, 1113-1154` (`ReferenceCampaignValidator::validate`, `execute_reference_action`) | `DeclareWar` on ineligible minor partially mutates `WorldState` and desyncs caches |
| `CODE-002` | `🟡 Major` | `general / authenticity` | `crates/fog_of_war/src/testkit.rs:78-86, 376-381, 502` (`is_controlled_by_active_power`, `ReferenceEconomyValidator`, `ReferenceNavalAirValidator`) | `is_controlled_by_active_power` ignores capitulated minors in production and naval actions |
| `CODE-003` | `🟡 Major` | `authenticity / general` | `crates/fog_of_war/src/testkit.rs:1786-1921` (`run_simulation_engine_conformance_suite`) | Conformance suite skips `DomainNotSupported` checks when disabled fixture actions are `None` |
| `CODE-004` | `🟡 Major` | `general` | `crates/fog_of_war/src/testkit.rs:1395-1447` (`ReferenceEngine::{spawn_ground_unit, add_port_ship, add_air_wing}`) | Failed `ReferenceEngine` spawn helpers leak `next_entity_seq` and mutate `state_hash()` |
| `CODE-005` | `🟡 Major` | `security` | `Cargo.toml:13` (`[workspace.dependencies].serde_json`, inherited by `crates/fog_of_war/Cargo.toml:15`, `crates/xtask/Cargo.toml:13`) | Workspace `serde_json` pin `1.0.154` has three published RustSec advisories |
| `CODE-006` | `🟡 Major` | `authenticity` | `crates/fog_of_war/src/visibility.rs:721-892` (`chunk_grants_visibility`, `probe_hex_visible_for_side`) | Targeted visibility probe lacks tests for six sensor types and cross-chunk bounds |
| `CODE-007` | `🟡 Major` | `authenticity` | `crates/fog_of_war/src/validation.rs:158-207, 396-456, 556-748` (`ValidationView`) | `ValidationView::Live` lacks tests for redaction, embarked exclusion, and ZOC bounds |
| `CODE-008` | `🟡 Major` | `authenticity` | `crates/fog_of_war/src/testkit.rs:202-954`, `crates/fog_of_war/src/projection.rs:169-176` (`Reference*Validator`, `wrap_safe_i64`) | `ReferenceEngine` negative validation paths and `wrap_safe_i64` overflow lack tests |
| `CODE-009` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/session.rs:1123-1158` (`SimulationEngine`) | Public `SimulationEngine` trait methods omit `# Errors` and parameter documentation |
| `CODE-010` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/digest.rs:331, 402, 487, 512, 537, 562, 590, 618` (`hash_combat_support`, `compute_chunk_digest`) | Abbreviated identifiers `tf_count` and `vis` violate naming rules in `digest.rs` |
| `CODE-011` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/digest.rs:364-645, 673-874` (`compute_chunk_digest`, `compute_header_digest`) | Oversized digest functions repeat entity visibility dispatch in `digest.rs` |
| `CODE-012` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/projection.rs:1084, 1206, 1571-1851` (`TheaterSubtreeRefs`, `build_theater_fow_slice_from_fow_view`, `project_live_chunk_bucket`, `build_live_render_slice`) | Abbreviated identifiers `TheaterSubtreeRefs`, `subtree_refs`, and `vis` in `projection.rs` |
| `CODE-013` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/projection.rs:765-895, 983-1081, 1164-1357, 1527-1744, 1775-2035` (`build_fow_view`, `validate_theater_scope*`, `build_theater_fow_slice_from_fow_view`, `project_live_chunk_bucket`, `build_*_render_slice`) | Oversized projection functions duplicate theater validation and render-slice logic |
| `CODE-014` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/testkit.rs:795, 801, 813, 1000, 1200, 1239` (`validate_rebase_air`, `execute_reference_action`) | Abbreviated `dest_*` local variable names violate naming rules in `testkit.rs` |
| `CODE-015` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/testkit.rs:118-199, 579-710, 771-828, 987-1294, 1699-1963` (`execute_reference_action`, `run_simulation_engine_conformance_suite`, `validate_*`) | Oversized `testkit.rs` functions duplicate movement path and facility access validation |
| `CODE-016` | `🟡 Major` | `contract_readability` | `crates/fog_of_war/src/overflow_tests.rs:49-333, 372-492` (`minimal_overflow_world`, `fow_session_mutators_fail_closed_with_zero_mutation_at_revision_and_epoch_ceilings`) | Oversized test fixture builder and overflow test case in `overflow_tests.rs` |
| `CODE-017` | `🟢 Nit` | `runtime_resilience` | `crates/fog_of_war/src/session.rs:983-1058` (`FowSession::complete_turn`) | `complete_turn` leaves active caches stale if Step 6 fails post-mutation |
| `CODE-018` | `🟢 Nit` | `authenticity` | `crates/fog_of_war/src/visibility.rs:249-255` (`for_each_hex_in_radius`) | Redundant row-bound clamping before out-of-range skip in `for_each_hex_in_radius` |
| `CODE-019` | `🟢 Nit` | `contract_readability` | `crates/fog_of_war/src/events.rs:122-263, 333-448` (`filter_domain_event_for_side`, `filter_combat_report_for_side`) | Borderline function lengths and repeated combat force filtering in `events.rs` |
| `CODE-020` | `🟢 Nit` | `contract_readability` | `crates/fog_of_war/src/session.rs:741-837, 956-1071` (`FowSession::execute_action`, `FowSession::complete_turn`) | Borderline function lengths in `FowSession::execute_action` and `complete_turn` |
| `CODE-021` | `🟢 Nit` | `contract_readability` | `crates/fog_of_war/src/visibility.rs:521-621, 673-718` (`apply_entity_sensors`, `compute_max_sensor_range`) | Borderline sensor pass length and repeated max-tier lookup in `visibility.rs` |

---

### [🔴 Blocker] CODE-001: `DeclareWar` on an Unaligned or Non-Belligerent-Controller Minor Irreversibly Partially Mutates `WorldState` and Desynchronizes `FowSession` Caches
* **Location**: `crates/fog_of_war/src/testkit.rs:453-473, 1113-1154` (`ReferenceCampaignValidator::validate`, `execute_reference_action`)
* **Contributing Lenses**: `general / authenticity`
* **Verbatim Evidence**:
  ```rust
  if let Some(actor_status) = world.nation_diplomatic_status(&actor_nation)
      && !actor_status.belligerent
  {
      world.set_nation_belligerent_true(&actor_nation).map_err(map_sim_core_error)?;
  ```
* **What's Wrong**:
  1. `ReferenceCampaignValidator::validate` (`testkit.rs:453-473`) approves `CampaignAction::DeclareWar { target }` whenever `target` exists, is not on `viewing_side`, is spawned, and has not capitulated. However, `sim_core::WorldState::set_nation_belligerent_true` (`crates/sim_core/src/mutators/diplomacy_events.rs:48-86`) fails closed on any `NationId::Minor` that is unaligned (`controlling_major_power.is_none()`, such as `norway` or `sweden`) or whose controlling major power is not yet belligerent (e.g. `hungary` while `germany.belligerent == false`). Consequently, `validate_action` returns `Ok(())` while `apply_action` fails with `ApplyActionError::Engine(SimCoreError)`.
  2. Worse, when a pre-war active power (e.g., `usa` on `allies` with `belligerent == false`) declares war on such a minor after syncing `active_fow_view()`, `execute_reference_action` (`testkit.rs:1122`) executes `world.set_nation_belligerent_true(&actor_nation)?` **before** validating or transitioning `target` (`testkit.rs:1140`). When `target` fails, `FowSession::execute_action` returns `Err(ApplyActionError::Engine(SimCoreError))` without bumping `world_epoch`, invalidating `active_fow_view_cache`, refreshing `Stage2ValidationView`, or emitting `WarEntered`—leaving `WorldState` irreversibly mutated (`usa.belligerent == true` and its aligned minors flipped) while `FowSession`/`FowTracker` skip resync and keep reporting stale `usa.belligerent == false`.
* **How to Fix**:
  1. In `ReferenceCampaignValidator::validate`, when `target` is `NationId::Minor { .. }` and `!target_status.belligerent`, require `target_status.controlling_major_power` to be `Some(controller)` with `view.major_power_view(&controller).is_some_and(|power| power.belligerent && !power.capitulated)` (returning `ValidationErrorCode::RuleViolation` or `BelligerentRequired` otherwise).
  2. In `execute_reference_action`, pre-check both `actor_nation` and `target` belligerency-transition preconditions before calling `world.set_nation_belligerent_true` so any error leaves `WorldState` and `FowSession` completely untouched.
* **Tests to Add**: Add regression tests in `crates/fog_of_war/tests/testkit_conformance.rs` invoking `validate_action` and `apply_action` for `DeclareWar` from a non-belligerent major power (`usa`) against (a) an unaligned neutral minor (`norway`) and (b) an aligned minor whose controller is non-belligerent, asserting `ValidationError`, unchanged `state_hash()`, and unchanged `active_fow_view()` diplomacy state.

---

### [🟡 Major] CODE-002: `is_controlled_by_active_power` Ignores `spawned` and `capitulated` on Aligned Minors
* **Location**: `crates/fog_of_war/src/testkit.rs:78-86, 376-381, 502` (`is_controlled_by_active_power`, `ReferenceEconomyValidator::validate`, `ReferenceNavalAirValidator::validate_assemble`)
* **Contributing Lenses**: `general / authenticity`
* **Verbatim Evidence**:
  ```rust
  fn is_controlled_by_active_power(view: &ValidationView<'_>, owner_nation: &NationId) -> bool {
      match owner_nation {
          NationId::Major { id } => id == view.active_power(),
          NationId::Minor { .. } => view
              .nation_diplomatic_status(owner_nation)
              .and_then(|status| status.controlling_major_power)
              .is_some_and(|controller| &controller == view.active_power()),
      }
  }
  ```
* **What's Wrong**:
  1. When an active non-capitulated major power (`uk`) controls an aligned minor (`belgium`) that is capitulated (`spawned == true`, `capitulated == true`, `controlling_major_power == Some("uk")`), `is_controlled_by_active_power` returns `true` because it ignores `status.spawned` and `status.capitulated`.
  2. For `EconomyAction::QueueProduction { owner_nation: NationId::Minor { id: "belgium" }, .. }` (`testkit.rs:376`), `validate_action` returns `Ok(())`, but `apply_action` fails inside `sim_core::WorldState::set_production_queue` with `ApplyActionError::Engine(SimCoreError)`.
  3. For `NavalAirAction::AssembleTaskForce { owner_nation: NationId::Minor { id: "belgium" }, ship_ids: [uk_ship], .. }` (`testkit.rs:502`), both `validate_action` and `apply_action` succeed because `sim_core::assemble_task_force` does not reject capitulated minors; since all `fog_of_war` projections filter entities through `is_nation_active_on_side` (`spawned && !capitulated`), the newly assembled task force and `uk`'s ships immediately vanish from `allies`'s views and cannot be moved, disbanded, or reassigned through `ValidationView`.
* **How to Fix**: Require `status.spawned && !status.capitulated` inside `is_controlled_by_active_power` (filtering `status` before extracting `controlling_major_power`) so all reference validators uniformly reject unspawned or capitulated aligned minor targets with `ValidationError`.
* **Tests to Add**: Add regression tests in `crates/fog_of_war/tests/testkit_conformance.rs` attempting `QueueProduction` and `AssembleTaskForce` owned by a capitulated aligned minor and asserting `ValidationError` rejection on both `validate_action` and `apply_action`.

---

### [🟡 Major] CODE-003: `run_simulation_engine_conformance_suite` Silently Skips `DomainNotSupported` Assertions When Disabled Fixture Actions Are `None`
* **Location**: `crates/fog_of_war/src/testkit.rs:1786-1921` (`run_simulation_engine_conformance_suite`)
* **Contributing Lenses**: `authenticity / general`
* **Verbatim Evidence**:
  ```rust
    } else if let Some(economy_action) = &fixture.stage2_economy_action {
        assert_action_rejected(
            &mut engine,
            economy_action,
            ValidationErrorCode::DomainNotSupported,
  ```
* **What's Wrong**:
  1. `docs/openspec/specs/fog_of_war/design.md` §2.4 #10 specifies that `run_simulation_engine_conformance_suite` must assert `ValidationErrorCode::DomainNotSupported` whenever a `supports_*` capability flag is `false`. Meanwhile `ConformanceFixture` (`testkit.rs:55-62`) and `verify_fixture_completeness` (`testkit.rs:1607-1618`) allow callers of partial-domain engines (such as Cut 4 `GroundSliceEngine`) to pass `None` for disabled domains' `Option<TurnAction>` fields.
  2. Because lines `1843-1850`, `1873-1880`, and `1914-1921` use `else if let Some(...)`, omitting those optional fixture actions silently skips all three `DomainNotSupported` assertions (and line `1786-1793` skips the Stage 2 `WrongTurnPhase` check for `TurnAction::NavalAir`). An engine that wrongly accepts or misclassifies disabled domains passes conformance with `Ok(())`. Existing tests in `crates/fog_of_war/tests/testkit_conformance.rs:444-507` did not catch this because `build_conformance_fixture` always populates `Some(...)` even when `supports_*` is `false`.
* **How to Fix**: When a `supports_*` capability flag is `false` and the corresponding fixture action is `None`, synthesize a deterministic domain probe action (for example, `EconomyAction::DevelopMine { hex: HexCoord::new(0, 0) }`, `CampaignAction::DeclareWar { target: NationId::Major { id: engine.active_power().clone() } }`, and a `NavalAirAction::MoveTaskForce` probe with a valid static `TaskForceId`) and unconditionally assert `ValidationErrorCode::DomainNotSupported` (plus Stage 2 `WrongTurnPhase` for the naval/air probe).
* **Tests to Add**: Add tests in `crates/fog_of_war/tests/testkit_conformance.rs` with `supports_economy: false`, `supports_campaign: false`, `supports_naval_air: false`, and `None` for all three optional fixture actions, verifying that a compliant ground-only engine passes while `FaultyEngine(AcceptDisabledEconomyDomain)` is rejected.

---

### [🟡 Major] CODE-004: Failed `ReferenceEngine` Spawn Helpers Mutate `WorldState::next_entity_seq` and `state_hash()`
* **Location**: `crates/fog_of_war/src/testkit.rs:1395-1447` (`ReferenceEngine::spawn_ground_unit`, `ReferenceEngine::add_port_ship`, `ReferenceEngine::add_air_wing`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  pub fn spawn_ground_unit(&mut self, unit: GroundUnitState) -> Result<UnitId, FowError> {
      self.session.mutate_world(|world| {
          let unit_id = world.allocate_unit_id().map_err(map_sim_core_error)?;
          world
              .spawn_ground_unit(unit_id.clone(), unit)
              .map_err(map_sim_core_error)?;
          Ok((unit_id, Vec::new(), Vec::new()))
      })
  }
  ```
* **What's Wrong**: `world.allocate_unit_id()`, `world.allocate_ship_id()` (`testkit.rs:1426`), and `world.allocate_air_wing_id()` (`testkit.rs:1441`) increment `world.turn_meta.next_entity_seq` **before** `sim_core` validates the entity placement. If `spawn_ground_unit` fails (e.g., occupied hex, sea hex, or `strength_bps == 0`), or `add_port_ship` fails on a non-port hex, or `add_air_wing` fails on a non-airfield hex, `mutate_world` returns `Err(FowError { code: SimCoreError, .. })` without bumping `world_epoch`, yet `next_entity_seq` remains permanently incremented and `engine.state_hash()` is mutated.
* **How to Fix**: Pre-validate entity placement preconditions via read-only `WorldState` and `StaticScenario` queries (unit type and `refit_tier` via `effective_*_stats`, active controller via `controlling_major_power` + `nation_diplomatic_status`, operational `command_node_id`, strength/HP bounds `1..=BPS_SCALE`, terrain/facility/occupancy/directive-target bounds) prior to invoking `world.allocate_*_id()`.
* **Tests to Add**: Add unit/integration tests in `crates/fog_of_war/tests/testkit_conformance.rs` calling `spawn_ground_unit`, `add_port_ship`, and `add_air_wing` with invalid placements and asserting `Err(FowErrorCode::SimCoreError)` with bit-identical `engine.state_hash()` before and after.

---

### [🟡 Major] CODE-005: Workspace `serde_json` Pin (`1.0.154`) Affected by Published RustSec Advisories
* **Location**: `Cargo.toml:13` (`[workspace.dependencies].serde_json`, inherited by `crates/fog_of_war/Cargo.toml:15` and `crates/xtask/Cargo.toml:13`)
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```toml
  [workspace.dependencies]
  serde = { version = "1.0.229", features = ["derive"] }
  serde_json = "1.0.154"
  ```
* **What's Wrong**: The workspace pins `serde_json = "1.0.154"` (locked to `1.0.154` in `Cargo.lock` and inherited by `crates/fog_of_war` and `crates/xtask`). Version `1.0.154` is affected by three published December 2026 RustSec advisories:
  1. `RUSTSEC-2026-0650` (affects `>=1.0.29, <1.0.157`; fixed in `1.0.157`): Stack-overflow DoS (CWE-674) when parsing untrusted JSON containing `$serde_json::private::RawValue` into `serde_json::Value`, bypassing the 128-level recursion depth limit.
  2. `RUSTSEC-2026-0649` (affects `>=1.0.131, <1.0.157`; fixed in `1.0.157`): Deserializing `serde_json::value::RawValue` from a `serde_json::Map<String, Value>` skips JSON validation, allowing structure/field injection on re-serialization.
  3. `RUSTSEC-2026-0659` (affects `>=1.0.105, <1.0.156`; fixed in `1.0.156`): Deserializing JSON into a map with `bool` keys can produce a non-UTF-8 error message (UB) for keys starting with a non-ASCII byte.
  4. Although the vulnerable code paths are not exercised by `crates/fog_of_war` or `crates/xtask` today (`raw_value` is disabled and untrusted inputs deserialize into concrete structs without `bool`-keyed maps), leaving the workspace pin at `1.0.154` exposes downstream workspace crates (`wasm_bridge`, `match_protocol`, `llm_orchestrator`) to these advisories.
* **How to Fix**: Update `serde_json` in `Cargo.toml` to `"1.0.157"` (or newer), refresh `Cargo.lock` via `cargo update -p serde_json`, and update the pinned dependency table in `docs/openspec/specs/fog_of_war/design.md` §2.6.

---

### [🟡 Major] CODE-006: Untested Persistent Sensor & Multi-Chunk Branches in `probe_hex_visible_for_side`
* **Location**: `crates/fog_of_war/src/visibility.rs:721-892` (`chunk_grants_visibility`, `probe_hex_visible_for_side`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
      for chunk_y in min_chunk_y..=max_chunk_y {
          for chunk_x in min_chunk_x..=max_chunk_x {
              let chunk_id = ChunkId(u32::from(chunk_y) * u32::from(chunk_cols) + u32::from(chunk_x));
              if chunk_grants_visibility(world, side, chunk_id, target_coord) {
                  return true;
  ```
* **What's Wrong**: `probe_hex_visible_for_side` and `chunk_grants_visibility` implement an independent `O(local_chunks)` visibility path separate from `derive_side_visibility` that directly gates `CINV-2` redaction of `SurpriseEncounter`, `FacilityReconciled`, and `CombatReport` outside Stage 2. Across all `TargetTestFiles`, every event and combat-report test runs on the single-chunk `8x5` `baseline_world`, exercising only `transient_reveals`, direct owned land hexes, and `chunk.task_forces`. Six of the eight persistent sensor branches (`facility_visible` at lines 841–866, `chunk.fixed_attachments` at 733–741, `chunk.field_hqs` at 743–751, `chunk.ground_units` at 753–765, `chunk.port_ships` at 767–778, and `chunk.air_wings` at 791–802), capitulated-owner / paid-refit gating in this path, and multi-chunk cross-boundary scanning (lines 871–889 across distinct `16x16` chunks) are unexercised.
* **How to Fix**: Add tests asserting `probe_hex_visible_for_side` parity against `derive_side_visibility` across a multi-chunk map (`multi_chunk_world`) and across every persistent sensor source.
* **Tests to Add**: Add unit or integration tests in `crates/fog_of_war/tests/visibility_and_recon.rs` (or a `#[cfg(test)]` module in `visibility.rs`) covering cross-`16x16`-chunk-boundary sensing, each of the six untested persistent sensor branches (adjacent owned facility, fixed attachment, `FieldHq`, ground unit with `refit_tier`, port ship, and air wing), and capitulated-entity exclusion.

---

### [🟡 Major] CODE-007: Untested FoW Allowlist Redaction & Boundary Branches in `ValidationView::Live`
* **Location**: `crates/fog_of_war/src/validation.rs:158-207, 396-456, 556-748` (`ValidationView`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
              ValidationViewBacking::Live { world, visibility } => {
                  let route = world.static_scenario().convoy_routes().get(route_id)?;
                  if !is_power_on_side(world, &route.sender, visibility.side_id()) {
                      return None;
                  }
  ```
* **What's Wrong**: `ValidationViewBacking::Live` re-implements allowlist redaction and entity filtering directly against authoritative `WorldState` (`CINV-2`, `CINV-4`), yet `crates/fog_of_war/tests/stage2_and_validation.rs:561-715` only checks own-side/positive cases for several privacy and boundary paths on `Live`:
  1. `major_power_view` (`166-174`) and `minor_nation_view` (`188-204`) are only called for own-side `"uk"` and `"canada"`, leaving enemy/neutral private-field redaction (`morale_bps: None`, `mobilization_bps: None`, `default_command_node_id: None`) untested on `Live`.
  2. `convoy_interdiction_bps` (`403-405`) is only called for own-side `"atlantic_lend_lease"`, leaving the non-own route `!is_power_on_side(...) -> None` guard untested.
  3. `hex_view` (`444-454`) is only called for own persistent London `hex_id(0, 1)`, leaving unseen-unowned `None` elision (`451-453`), spotted-enemy `supply_level` redaction, unseen-enemy dynamic-field redaction, and out-of-bounds `None` untested on `Live`.
  4. `spotted_ground_unit` embarked exclusion (`561-563`), `friendly_ground_unit_at` enemy exclusion (`604`), `spotted_ground_unit_at` friendly exclusion (`628`), `friendly_port_ship_count`/`friendly_air_wing_count` enemy-hex & OOB `0` branches (`644-692`), and `is_hex_in_spotted_enemy_zoc` `Ok(false)` negative controls (non-belligerent power or unspotted adjacent enemy, `728-739`) are never exercised on `Live`.
* **How to Fix**: Expand the live-vs-`FowView` parity tests to cover every redaction, exclusion, out-of-bounds, and negative-ZOC branch on `ValidationView::Live`.
* **Tests to Add**: Extend `validation_view_matches_fow_view_with_exact_value_equality_across_all_accessors` in `crates/fog_of_war/tests/stage2_and_validation.rs` (plus a complementary Axis/enemy-route parity test) verifying exact equality between `ValidationView::from_live` and `ValidationView::from_fow_view` across all redaction, embarked-exclusion, OOB, and negative-ZOC cases.

---

### [🟡 Major] CODE-008: Untested Negative Validation Paths in `ReferenceEngine` and Economy `SafeI64` Overflow Branch in `projection.rs`
* **Location**: `crates/fog_of_war/src/testkit.rs:202-954`, `crates/fog_of_war/src/projection.rs:169-176` (`ReferenceGroundValidator`, `ReferenceEconomyValidator`, `ReferenceCampaignValidator`, `ReferenceNavalAirValidator`, `wrap_safe_i64`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  fn wrap_safe_i64(amount: i64) -> Result<SafeI64, FowError> {
      SafeI64::new(amount).map_err(|_| {
          FowError::new(
              FowErrorCode::IntegerOverflow,
              "economy integer exceeded JSON-safe 53-bit integer bounds",
  ```
* **What's Wrong**:
  1. In `crates/fog_of_war/src/testkit.rs`, `ReferenceNavalAirValidator` (`483-954`, all 6 naval/air actions), `ReferenceCampaignValidator` (`434-480`), `ReferenceEconomyValidator::QueueProduction` (`370-424`), `ReferenceGroundValidator::validate_move_field_hq` (`202-251`), and `ReferenceGroundValidator::validate_reassign` (`254-286`) have zero negative/error-path tests in `crates/fog_of_war/tests/testkit_conformance.rs`, and the `ConvoyMissionKind::Raid`/`Clear` and `AirDirectiveKind::StandDown` execution branches (`1220-1280`) are never exercised.
  2. In `crates/fog_of_war/src/projection.rs:169-176`, `wrap_safe_i64`'s `FowErrorCode::IntegerOverflow` branch is reachable via public APIs whenever an economy `i64` field (`materials`, `fuel`, `manpower`, `available_ic`, `tech_progress_ic`, or queued `remaining_ic`/`total_ic`) exceeds `sim_core::MAX_JS_SAFE_INT`, yet zero tests exercise this fail-closed path.
* **How to Fix**: Add table-driven negative validation/execution tests for `ReferenceEngine` and add a 53-bit integer overflow boundary test for `wrap_safe_i64`.
* **Tests to Add**:
  1. Table-driven negative validation and alternate-mode execution tests (`Raid`/`Clear`/`StandDown`) in `crates/fog_of_war/tests/testkit_conformance.rs`.
  2. Boundary test in `crates/fog_of_war/tests/projections_and_allowlists.rs` (or `crates/fog_of_war/src/overflow_tests.rs`) seeding an economy stockpile or `tech_progress_ic` at `sim_core::MAX_JS_SAFE_INT + 1` and asserting `FowErrorCode::IntegerOverflow` on `project_fow_view` and `project_live_observer_view`.

---

### [🟡 Major] CODE-009: Missing `# Errors` and Parameter Documentation on Public `SimulationEngine` Trait Methods
* **Location**: `crates/fog_of_war/src/session.rs:1123-1158` (`SimulationEngine`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Projects a dynamically AO-bounded [`TheaterFowSlice`] for `theater_node_id`.
  fn theater_fow_slice(
      &self,
      side: &SideId,
      major_power_id: &MajorPowerId,
      theater_node_id: &CommandNodeId,
      ao_margin_hexes: Option<u8>,
  ) -> Result<TheaterFowSlice, FowError>;
  ```
* **What's Wrong**: `AGENTS.md` (Doc comments) requires every public function or method to document what a caller must know: inputs, result, and errors raised. All 14 fallible methods on the public trait `SimulationEngine` (`active_fow_view`, `fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, `observer_view`, `observer_render_slice`, `turn_event_log`, `combat_reports`, `begin_stage2`, `finish_stage2`, `validate_action`, `apply_action`, and `end_turn`) omit `# Errors` documentation, and `theater_fow_slice`, `render_slice`, and `observer_render_slice` omit explanation of parameters such as `side`, `major_power_id`, `ao_margin_hexes`, and `viewport`.
* **How to Fix**: Add `# Errors` sections and parameter descriptions to all 14 fallible methods on `SimulationEngine`, matching the contract documentation already provided on `FowSession`.

---

### [🟡 Major] CODE-010: Abbreviated Identifiers (`tf_count`, `vis`) in `digest.rs`
* **Location**: `crates/fog_of_war/src/digest.rs:331, 402, 487, 512, 537, 562, 590, 618` (`hash_combat_support`, `compute_chunk_digest`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let tf_count = u64::try_from(support.supporting_task_forces.len()).unwrap_or(u64::MAX);
  ```
  ```rust
  let hex_visibility =
      visibility.map_or(HexVisibility::Persistent, |vis| vis.visibility_of(hex_id));
  ```
* **What's Wrong**: `AGENTS.md` (Names) forbids abbreviations and dropped letters unless the design or an external interface uses that exact term. `digest.rs` uses 2 abbreviated identifiers across 8 sites not defined in `design.md`: `tf_count` (`331`) and `vis` (`402, 487, 512, 537, 562, 590, 618`).
* **How to Fix**: Rename `tf_count` to `task_force_count` and `vis` to `side_visibility` (or `visibility_mask` where `visibility` is already in scope).

---

### [🟡 Major] CODE-011: Oversized Digest Functions and Repeated Entity-Dispatch Pattern in `digest.rs`
* **Location**: `crates/fog_of_war/src/digest.rs:364-645, 673-874` (`compute_chunk_digest`, `compute_header_digest`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  fn compute_chunk_digest(
      world: &WorldState,
      chunk_id: ChunkId,
      chunk_x: u16,
      chunk_y: u16,
      visibility: Option<&SideVisibility>,
  ) -> [u8; 32] {
  ```
* **What's Wrong**: `AGENTS.md` (Layout) requires functions short enough to read on one screen and forbids repeating non-trivial blocks of logic. `compute_chunk_digest` spans 282 lines (`364-645`) and `compute_header_digest` spans 202 lines (`673-874`), each inlining 7–9 hashing phases. Additionally, lines `473-631` repeat the same `(viewing_side, visibility)` own-active vs. non-friendly-spotted branching across all 6 entity categories (mirroring `projection.rs::project_live_chunk_bucket`).
* **How to Fix**: Split `compute_chunk_digest` into focused phase helpers (`hash_chunk_hexes`, `hash_chunk_static_overlays`, and per-category entity hashing helpers), split `compute_header_digest` into section helpers (`hash_turn_header`, `hash_diplomacy_section`, `hash_economy_section`, `hash_non_hex_entities`), and factor the repeated own-active/spotted entity visibility classification into a shared crate helper.

---

### [🟡 Major] CODE-012: Abbreviated Identifiers (`TheaterSubtreeRefs`, `subtree_refs`, `vis`) in `projection.rs`
* **Location**: `crates/fog_of_war/src/projection.rs:1084, 1206, 1571, 1597, 1626, 1659, 1693, 1720, 1851` (`TheaterSubtreeRefs`, `build_theater_fow_slice_from_fow_view`, `project_live_chunk_bucket`, `build_live_render_slice`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  struct TheaterSubtreeRefs<'a> {
  ```
  ```rust
  (Some(side), Some(vis)) => {
  ```
* **What's Wrong**: `AGENTS.md` (Names) forbids abbreviations not defined by the design or an external interface. `projection.rs` uses 3 abbreviated identifiers across 9 sites: `TheaterSubtreeRefs` (`1084`), `subtree_refs` (`1206`), and `vis` (`1571, 1597, 1626, 1659, 1693, 1720, 1851`).
* **How to Fix**: Rename `TheaterSubtreeRefs` to `TheaterSubtreeReferences`, `subtree_refs` to `subtree_references`, and `vis` to `side_visibility` (or `visibility_mask`).

---

### [🟡 Major] CODE-013: Oversized Projection Functions and Duplicated Logic in `projection.rs`
* **Location**: `crates/fog_of_war/src/projection.rs:765-895, 983-1081, 1164-1357, 1527-1744, 1775-2035` (`build_fow_view`, `validate_theater_scope`, `validate_theater_scope_live`, `build_theater_fow_slice_from_fow_view`, `project_live_chunk_bucket`, `build_live_render_slice`, `build_frozen_stage2_render_slice`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub(crate) fn project_live_chunk_bucket(
      world: &WorldState,
      chunk_id: ChunkId,
      chunk_revision: u32,
      visibility: Option<&SideVisibility>,
  ) -> Result<FrozenChunkBucket, FowError> {
  ```
* **What's Wrong**:
  1. Five functions in `projection.rs` far exceed one screen: `project_live_chunk_bucket` (218 lines), `build_theater_fow_slice_from_fow_view` (194 lines), `build_frozen_stage2_render_slice` (137 lines), `build_fow_view` (131 lines), and `build_live_render_slice` (121 lines).
  2. `validate_theater_scope` and `validate_theater_scope_live` (`983-1081`) duplicate the identical four validation branches and error messages.
  3. `build_live_render_slice` and `build_frozen_stage2_render_slice` (`1775-2035`) duplicate viewport chunk iteration, overlay collection, and `16x16` hex-tile rasterization, and `project_live_chunk_bucket` repeats the 6-category own-vs-spotted projection pattern.
* **How to Fix**: Extract a shared `validate_theater_scope_fields` helper, factor a shared render-slice assembly helper parameterized over live vs. frozen chunk sources, and split `build_fow_view`, `build_theater_fow_slice_from_fow_view`, and `project_live_chunk_bucket` into per-category/per-step helpers.

---

### [🟡 Major] CODE-014: Abbreviated `dest_*` Local Variable Names in `testkit.rs`
* **Location**: `crates/fog_of_war/src/testkit.rs:795, 801, 813, 1000, 1200, 1239` (`ReferenceNavalAirValidator::validate_rebase_air`, `execute_reference_action`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let dest_hex_id = scenario.hex_id(target_airfield_hex).map_err(|_| {
      ValidationError::new(
          ValidationErrorCode::OutOfBounds,
          "target airfield hex is out of bounds",
      )
  })?;
  ```
* **What's Wrong**: `AGENTS.md` (Names) forbids abbreviations not defined by the design or an external interface. `testkit.rs` uses the abbreviation `dest` 6 times across 4 local variable names: `dest_hex_id` (`795`), `dest_static` (`801`), `dest_owner` (`813`), and `dest_hex` (`1000, 1200, 1239`).
* **How to Fix**: Rename `dest_hex_id`, `dest_static`, `dest_owner`, and `dest_hex` to `destination_hex_id` (or `target_hex_id`), `destination_static`, `destination_owner`, and `destination_hex`.

---

### [🟡 Major] CODE-015: Oversized Functions and Duplicated Validation Blocks in `testkit.rs`
* **Location**: `crates/fog_of_war/src/testkit.rs:118-199, 579-710, 771-828, 987-1294, 1699-1963` (`execute_reference_action`, `run_simulation_engine_conformance_suite`, `ReferenceGroundValidator::validate_move_unit`, `ReferenceNavalAirValidator::{validate_disband, validate_move_task_force, validate_rebase_air}`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  pub fn run_simulation_engine_conformance_suite<E, F>(
      build_engine: F,
      fixture: &ConformanceFixture,
  ) -> Result<(), String>
  ```
* **What's Wrong**: `AGENTS.md` (Layout) requires functions short enough to read on one screen and forbids repeating non-trivial blocks of logic. `execute_reference_action` is 308 lines (`987-1294`) and `run_simulation_engine_conformance_suite` is 265 lines (`1699-1963`). Additionally, `validate_move_unit` (`151-198`) and `validate_move_task_force` (`669-709`) duplicate the path-movement loop, while `validate_disband` (`615-641`) and `validate_rebase_air` (`801-827`) duplicate owned-facility and `can_share_friendly_access` checks.
* **How to Fix**: Split `execute_reference_action` into per-domain executor functions, split `run_simulation_engine_conformance_suite` into phase verification helpers (`verify_turn_start_phase`, `verify_stage2_freeze_phase`, `verify_live_execution_and_end_turn`, `verify_direct_live_bypass`), and extract shared path-step and facility-access validation helpers.

---

### [🟡 Major] CODE-016: Oversized Test Builder and Test Case in `overflow_tests.rs`
* **Location**: `crates/fog_of_war/src/overflow_tests.rs:49-333, 372-492` (`minimal_overflow_world`, `fow_session_mutators_fail_closed_with_zero_mutation_at_revision_and_epoch_ceilings`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  fn minimal_overflow_world(match_seed: u64) -> WorldState {
  ```
* **What's Wrong**: `AGENTS.md` (Layout and Tests) requires keeping functions short enough to read on one screen and keeping test helpers small. `minimal_overflow_world` spans 285 lines (`49-333`) constructing every `ScenarioBundle` section inline, and `fow_session_mutators_fail_closed_with_zero_mutation_at_revision_and_epoch_ceilings` spans 121 lines (`372-492`).
* **How to Fix**: Split `minimal_overflow_world` into concise section builders (map/weather, factions, unit types/OOB, economy, roles) and extract a `run_mutator_expecting_overflow` helper from the test loop.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-017` | `crates/fog_of_war/src/session.rs:983-1058` (`FowSession::complete_turn`) | `world_epoch` bump and cache invalidation happen in Step 8; if Step 6 fails after Step 3 `advance_turn` mutates `WorldState`, active caches stay stale. | Advance `self.world_epoch`, invalidate active caches, and reset stage immediately after `advance_turn(&mut self.world)?` succeeds in Step 3. |
| `CODE-018` | `crates/fog_of_war/src/visibility.rs:249-255` (`for_each_hex_in_radius`) | `center_r + min/max_delta_r + row_shift` is computed and clamped before recomputing identical unclamped `raw_min_row` / `raw_max_row` for the out-of-range skip. | Compute `raw_min_row` and `raw_max_row` first, skip columns outside `0..=max_y_i32`, then clamp to derive `min_row_i32` / `max_row_i32`. |
| `CODE-019` | `crates/fog_of_war/src/events.rs:122-263, 333-448` (`filter_domain_event_for_side`, `filter_combat_report_for_side`) | Functions span 142 and 116 lines (borderline screen length) and repeat attacker/defender own-vs-filtered force projection (`367-409`). | Factor a `project_combat_side_force` helper and extract `filter_surprise_encounter` / `filter_facility_reconciled` helpers. |
| `CODE-020` | `crates/fog_of_war/src/session.rs:741-837, 956-1071` (`FowSession::execute_action`, `FowSession::complete_turn`) | Functions span 97 and 116 lines (borderline one-screen layout guideline). | Extract private helpers for log snapshot/prune/clear in `complete_turn` and Stage 2 vs. live post-mutation tracking in `execute_action`. |
| `CODE-021` | `crates/fog_of_war/src/visibility.rs:521-621, 673-718` (`apply_entity_sensors`, `compute_max_sensor_range`) | `apply_entity_sensors` spans 101 lines and `compute_max_sensor_range` repeats the 5-line `tech_track -> max_tier` lookup 3 times. | Extract a `track_max_tier` helper for `compute_max_sensor_range` and optionally split `apply_entity_sensors` by entity domain. |

---

### Pre-Existing (Untouched, Non-Blocking)

The following `contract_readability` observations apply strictly to untouched pre-cut `brownfield` code and are excluded from active severity counts and the audit verdict:

* **`[PRE-EXISTING] [🟢 Nit]` Abbreviated identifiers in untouched `brownfield` code**:
  * `crates/scenario_schema/src/types/mod.rs:72, 632` (`err_msg` in `define_id_newtype!`, `dest_byte` in `ScenarioBundleHash::from_hex`)
  * `crates/sim_core/src/math.rs:347, 386` (`dst` parameter in `checked_add_materials` and `checked_sub_materials`)
  * `crates/xtask/src/lib.rs:66` (`rel_path` field on `DriftItem`)
* **`[PRE-EXISTING] [🟢 Nit]` Single-letter non-loop-index parameters in untouched `brownfield` code**:
  * `crates/sim_core/src/state.rs:469` (`are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId)`)
  * `crates/sim_core/src/static_scenario.rs:64, 963` (`hex_distance(a: HexCoord, b: HexCoord)` and `are_sea_zones_adjacent(&self, a: &SeaZoneId, b: &SeaZoneId)`)
* **`[PRE-EXISTING] [🟢 Nit]` Missing doc comments on `#[cfg(not(windows))]` stub functions in untouched `brownfield` code**:
  * `crates/xtask/src/lib.rs:803-806, 848-851` (`is_reparse_point` and `remove_symlink_or_reparse` non-Windows stubs).

---

## 3. Recommended Action Plan

1. **Resolve the `🔴 Blocker` in `testkit.rs` (`CODE-001`)**:
   * Enforce `sim_core::set_nation_belligerent_true` preconditions for minor targets in `ReferenceCampaignValidator::validate` and pre-check both `actor_nation` and `target` in `execute_reference_action` before mutating `WorldState`, backed by regression tests in `testkit_conformance.rs`.
2. **Fix Remaining `testkit.rs` Behavioral Majors & Workspace Dependency Pin (`CODE-002`–`CODE-005`)**:
   * Add `status.spawned && !status.capitulated` filtering to `is_controlled_by_active_power` (`CODE-002`).
   * Synthesize fallback domain probe actions in `run_simulation_engine_conformance_suite` whenever `supports_*` is `false` and the optional fixture action is `None` (`CODE-003`).
   * Pre-validate entity placement before allocating entity IDs in `ReferenceEngine::{spawn_ground_unit, add_port_ship, add_air_wing}` (`CODE-004`).
   * Bump workspace `serde_json` to `1.0.157` (or newer) in `Cargo.toml`, update `Cargo.lock`, and sync `design.md` §2.6 (`CODE-005`).
3. **Close Targeted Test Coverage Gaps (`CODE-006`–`CODE-008`)**:
   * Add multi-chunk and all-sensor-branch parity tests for `probe_hex_visible_for_side` (`CODE-006`).
   * Expand `ValidationView::Live` parity tests for enemy redaction, non-own convoy routes, unseen/OOB hexes, embarked exclusion, and negative ZOC (`CODE-007`).
   * Add table-driven negative validation and alternate-mode tests for `ReferenceEngine` plus `SafeI64` overflow tests for `wrap_safe_i64` (`CODE-008`).
4. **Address `AGENTS.md` Readability & Documentation Findings (`CODE-009`–`CODE-016`) and Nits (`CODE-017`–`CODE-021`)**:
   * Add `# Errors` and parameter documentation to all 14 fallible `SimulationEngine` methods (`CODE-009`).
   * Replace abbreviated identifiers (`tf_count`, `vis`, `TheaterSubtreeRefs`/`subtree_refs`, `dest_*`) across `digest.rs`, `projection.rs`, and `testkit.rs` (`CODE-010`, `CODE-012`, `CODE-014`).
   * Decompose oversized functions and factor duplicated validation/hashing/render-slice helpers across `digest.rs`, `projection.rs`, `testkit.rs`, and `overflow_tests.rs` (`CODE-011`, `CODE-013`, `CODE-015`, `CODE-016`), and apply the small resilience/cleanup nits (`CODE-017`–`CODE-021`).
