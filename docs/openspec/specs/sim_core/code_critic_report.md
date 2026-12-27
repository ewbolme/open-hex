---
sdd_report_id: CCR-sim_core
sdd_subsystem_id: sim_core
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
  - crates/scenario_schema/src/lib.rs
  - crates/scenario_schema/src/validate.rs
  - crates/sim_core/src/checkpoint.rs
  - crates/sim_core/src/mutators/command.rs
  - crates/sim_core/src/mutators/diplomacy_events.rs
  - crates/sim_core/src/mutators/economy.rs
  - crates/sim_core/src/mutators/ground.rs
  - crates/sim_core/src/mutators/hexes.rs
  - crates/sim_core/src/mutators/mod.rs
  - crates/sim_core/src/mutators/naval_air.rs
  - crates/sim_core/src/mutators/turn_lifecycle.rs
  - crates/sim_core/src/spatial.rs
  - crates/sim_core/src/static_scenario.rs
iteration: 2
---

# Code Critic Report: `sim_core` (Iteration 2)

## 1. Executive Summary

* **Overall Verdict**: `APPROVED` (`sdd_status: OK`)
* **Active Finding Counts**: `0` 🔴 Blocker, `0` 🟡 Major, `0` 🟢 Nit (`0` in-delta/repair findings, `0` `[EARLIER-ROUND MISS]` findings).
* **Prior-Finding Closure (`CODE-001`–`CODE-037`)**: All `37` Iteration 1 findings are accounted for one-to-one (`28` `RESOLVED` with direct current-code and diff evidence across the swarm; `9` `HONORED` across `7` `REJECTED` and `2` `DEFERRED` dispositions; `0` `OPEN`, `0` `PARTIAL`).
* **Swarm Execution & Pruning**:
  * **Dispatched & Completed (10 sharded tasks across 5 lenses, 0 dropouts)**: `sdd_egm_code_auditor_authenticity` (`shard-1`, `shard-2`), `sdd_egm_code_auditor_security` (`shard-1`, `shard-2`), `sdd_egm_code_auditor_runtime_resilience` (`shard-1`, `shard-2`), `sdd_egm_code_auditor_general` (`shard-1`, `shard-2`), and `sdd_egm_code_auditor_contract_readability` (`shard-1`, `shard-2`). Every task returned `🟢 PASS`.
  * **Upstream Pre-Dispatch Pruned (2 lenses)**: `sdd_egm_code_auditor_agentic_security` and `sdd_egm_code_auditor_prompt_governance` recorded `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` §4.3.2 declares `Eval Scope: None` and zero prompt/skill/agent blueprint files are in scope).
* **Compaction & Clean Full-Audit Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles` (`13` files): All `13` files audited in `full` mode this round (`crates/scenario_schema/src/{lib.rs, validate.rs}`, `crates/sim_core/src/{checkpoint.rs, spatial.rs, static_scenario.rs}`, and `crates/sim_core/src/mutators/{command.rs, diplomacy_events.rs, economy.rs, ground.rs, hexes.rs, mod.rs, naval_air.rs, turn_lifecycle.rs}`) completed across every covering critic with explicit `compacted: false`. The remaining `4` files (`crates/sim_core/src/{hash.rs, math.rs, state.rs}` and `crates/xtask/src/lib.rs`) were audited in `delta` mode with `compacted: false` across all covering critics and are excluded from `CleanFullAuditedFiles` by policy (retaining their Iteration 1 clean-full status).
* **Key Takeaways**:
  1. **Irreversible State-Corruption Blocker (`CODE-001`) Closed**: `WorldState::capitulate_nation` (`mutators/diplomacy_events.rs`) now executes `ensure_no_cross_power_embarked_units` upfront before mutating `capitulated = true`, failing closed with `SimErrorCode::InvalidStateTransition` and matching `is_embark_diplomatically_compatible` exactly.
  2. **Diplomatic, Economy, Tech-Floor & Spatial Fixes Verified (`CODE-002`–`CODE-005`, `CODE-009`)**: Symmetric cross-power embarkation compatibility, capitulated major-power production queue rejection (preserving `Vec::new()` cleanup), aligned-minor `disband_task_force` diplomatic status checks, `initial_tech_tiers` checkpoint floor enforcement, and independent diagonal/sloped `supercover_chunk_indices` viewport assertions are all verified closed with strictly additive regression tests and zero test tampering.
  3. **Modularity, Atomicity, Security & Readability Closures Verified (`CODE-015`–`CODE-030`, `CODE-032`–`CODE-037`)**: The `mutators/world.rs` domain split, single-screen helper extractions, `DigestHex` delegation to `ScenarioBundleHash`, defensive rollback in `apply_minor_theater_binding`, upfront coordinate pre-validation in `collect_excess_embarked_units`, non-regular special-file pruning in `prune_stale_in_dir`, doc comments, and full-vocabulary renames (preserving Cut 1 brownfield `MANAGED_SUBDIRS` and `DriftItem::rel_path`) introduced zero behavioral or resilience regressions.

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| *(None)* | — | — | — | Zero active findings; all 10 critic tasks passed cleanly |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | Verified by `general`, `authenticity`, `security`, and `runtime_resilience` (`shard-2`): `WorldState::capitulate_nation` (`crates/sim_core/src/mutators/diplomacy_events.rs:318-361`) calls `ensure_no_cross_power_embarked_units` (`lines 139-178`, invoked at `347`) before mutating `capitulated = true`, failing closed with `SimErrorCode::InvalidStateTransition` for any unit owner, task-force owner, or controlling major power of a cross-controller embarked unit; additive regression test verified in `crates/sim_core/tests/cinv6_custody_and_roles.rs`. |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | Verified by `general`, `authenticity`, `security`, and `runtime_resilience` (`shard-2`): `is_embark_diplomatically_compatible` (`crates/sim_core/src/checkpoint.rs:337-378`, invoked at `checkpoint.rs:1075` and `mutators/ground.rs:200`) checks `!capitulated && belligerent` on both controlling major powers plus symmetric `can_share_friendly_access` in both directions; additive regression tests verified in `cinv6_custody_and_roles.rs` and `determinism_and_math.rs`. |
| `CODE-003` | `ACCEPTED (MODIFIED)` | `RESOLVED` | Verified by `general`, `authenticity`, `security`, and `runtime_resilience` (`shard-2`): `WorldState::set_production_queue` (`crates/sim_core/src/mutators/economy.rs:155-185`, lines `160-172`) rejects non-empty queues on capitulated major powers with `InvalidStateTransition` while permitting `Vec::new()` cleanup and validating each item via `validate_production_queue_item(..., true)`; additive regression test verified in `crates/sim_core/tests/hex_economy_and_events.rs`. |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | Verified by `general`, `authenticity`, `security`, and `runtime_resilience` (`shard-2`): `validate_task_force_disband_target` (`crates/sim_core/src/mutators/naval_air.rs:81-159`, lines `116-149`) enforces `task_force_owner_status.spawned && !task_force_owner_status.capitulated && (is_same_controlling_power || task_force_owner_status.belligerent)` alongside `can_share_friendly_access`; additive regression test verified in `crates/sim_core/tests/cinv6_custody_and_roles.rs`. |
| `CODE-005` | `ACCEPTED` | `RESOLVED` | Verified by `general`, `authenticity`, `security`, and `runtime_resilience` (`shard-2`): `validate_unlocked_tech_invariants` (`crates/sim_core/src/checkpoint.rs:1467-1481`) checks every `(power_id, track_id, initial_tier)` in `static_scenario.tech().initial_tech_tiers` and rejects `unlocked_tier < initial_tier` with `InvalidStateTransition`; additive regression test verified in `crates/sim_core/tests/determinism_and_math.rs`. |
| `CODE-006` | `DEFERRED` | `HONORED` | Workspace `Cargo.toml` / `Cargo.lock` `serde_json 1.0.154` pin is untouched (`--offline --locked` Cut 1 pin; unused `raw_value`/`bool`-keyed map advisory paths) and deferred to a separate online dependency refresh; respected by `security#shard-2`. |
| `CODE-007` | `REJECTED` | `HONORED` | Post-lock test-expansion demand over an approved test suite with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-008` | `REJECTED` | `HONORED` | Post-lock test-expansion demand (and conflicting wrong-domain assertion) with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | Verified by `authenticity#shard-2`: additive test `viewport_chunk_supercover_indexes_diagonal_corner_and_sloped_command_links` in `crates/sim_core/tests/spatial_and_kernels.rs` independently asserts `supercover_chunk_indices` (`crates/sim_core/src/static_scenario.rs:78-153`) orthogonal corner chunks `(1, 0)`/`(0, 1)` for `(1, 1) -> (20, 20)` and exact in-corridor vs. out-of-corridor chunk membership for `(1, 1) -> (35, 20)` via `query_viewport_chunks`. |
| `CODE-010` | `REJECTED` | `HONORED` | Post-lock test-expansion demand with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-011` | `REJECTED` | `HONORED` | Post-lock test-expansion demand with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-012` | `REJECTED` | `HONORED` | Post-lock test-expansion demand with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-013` | `REJECTED` | `HONORED` | Post-lock test-expansion demand with no production defect; Iteration 2 introduced no defect or rationale invalidation. |
| `CODE-014` | `REJECTED` | `HONORED` | Post-lock test-expansion demand with no production defect; respected by all five `shard-1` critics with zero behavioral changes in `crates/scenario_schema/src/validate.rs`. |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` (and `authenticity`/`general`/`runtime_resilience`): `crates/sim_core/src/checkpoint.rs` factored `validate_combat_support_owner_side` (`lines 173-193`) and split `build_role_topology` (`602-655`), `validate_diplomacy_weather_invariants` (`931-939`), `validate_entities_invariants` (`1373-1384`), `validate_economy_invariants` (`1576-1586`), and `initialize_world_from_static_scenario` (`2064-2123`) into single-screen helpers. |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/sim_core/src/checkpoint.rs` renamed all cited abbreviations (`hex_idx`, `dyn_hex`, `hex_dyn`, `tf_controller`, `init`) to `hex_index`, `dynamic_hex`, `task_force_controller`, and `initial_setup`. |
| `CODE-017` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` (and `general`/`security`): `crates/sim_core/src/spatial.rs` factored `update_command_link` (`236-255`), `insert_on_map_subordinate` (`260-287`), `move_on_map_subordinate` (`291-326`), `remove_on_map_subordinate` (`331-358`), and split `verify_coherence` (`1047-1080`) into four focused verification helpers. |
| `CODE-018` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/sim_core/src/spatial.rs` replaced `chunk_idx`, `sub_coord`, and `tf_coord` with `chunk_index` and `subordinate_coord`. |
| `CODE-019` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `StaticScenario::from_bundle` (`crates/sim_core/src/static_scenario.rs:587-661`) delegates to `build_intern_tables` (`265-336`), `expand_dense_hex_arena` (`423-522`, using `expand_overridden_hex` and `edge_direction_mask`), and `index_convoy_route_chunks` (`525-546`). |
| `CODE-020` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/sim_core/src/static_scenario.rs` replaced `hex_info`, `sea_id_opt`, `chunk_idx`, and `col` with `port_static` (`955`), `sea_zone_id` (`358, 440`), `chunk_index` (`461, 509, 540`), and `column`/`column_u16` (`85, 87, 458`). |
| `CODE-021` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `general`, `authenticity`, and `security` (`shard-2`): `crates/sim_core/src/math.rs` removed duplicated `nibble_to_hex`/`hex_nibble` helpers and delegates `DigestHex::{to_hex, from_hex}` (`250-268`) to `scenario_schema::ScenarioBundleHash`. |
| `CODE-022` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/xtask/src/lib.rs` added `///` doc comments to `encode_lower_hex` (`337`), `DiskEntry` (`737`), `collect_managed_entries` (`813`), `prune_stale_in_dir` (`877`), `join_relative_path` (`983`), and `normalize_path_for_lstat_strips_trailing_dot_segments` (`996`). |
| `CODE-023` | `ACCEPTED (MODIFIED)` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/xtask/src/lib.rs` renamed all private/local bindings (`formatter` at `168`, `relative_path`, `relative_prefix`, `subdirectory`, `join_relative_path` at `984`, `entries_by_relative_path` at `817`) while preserving Cut 1 public brownfield API `MANAGED_SUBDIRS` (`25`) and `DriftItem::rel_path` (`61`) per `INV-7`. |
| `CODE-024` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2`: `crates/sim_core/src/mutators/naval_air.rs` renamed locals to `task_force_controller` (`114, 415`), `remaining_capacity_usize` (`193`), `task_force_command_node_id` (`682`), and `unit_command_node_id` (`686`). |
| `CODE-025` | `ACCEPTED` | `RESOLVED` | Verified by all five `shard-2` critics: `mutators/world.rs` was replaced by focused domain modules `hexes.rs`, `economy.rs`, `diplomacy_events.rs`, and `turn_lifecycle.rs` wired in `crates/sim_core/src/mutators/mod.rs:4-10`. |
| `CODE-026` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` and `authenticity#shard-2`: `crates/sim_core/src/mutators/diplomacy_events.rs:94-136` factors shared morale/mobilization validation and update logic into `update_spawned_nation_bps`. |
| `CODE-027` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` and `general#shard-2`: `WorldState::align_or_spawn_minor_nation` (`crates/sim_core/src/mutators/command.rs:515-583`) delegates theater planning and installation to `plan_minor_theater_binding` (`118-204`) and `apply_minor_theater_binding` (`207-260`). |
| `CODE-028` | `ACCEPTED` | `RESOLVED` | Verified by all five `shard-1` critics: `crates/scenario_schema/src/validate.rs` renamed `prev` -> `previous` (`2926-2928`, `3885-3887`) and `prev_key` -> `previous_key` (`3013-3015`), with zero remaining `prev`/`prev_key` bindings. |
| `CODE-029` | `ACCEPTED` | `RESOLVED` | Verified by `security`, `runtime_resilience`, `authenticity`, and `general` (`shard-2`): `apply_minor_theater_binding` (`crates/sim_core/src/mutators/command.rs:207-260`) records `previous_node`/`previous_role` and rolls back both `entities.command_nodes` and `entities.power_roles` on `build_role_topology` `Err` (`228-258`) before mutating diplomacy or reveals. |
| `CODE-030` | `ACCEPTED` | `RESOLVED` | Verified by `runtime_resilience`, `security`, `authenticity`, and `general` (`shard-2`): `collect_excess_embarked_units` (`crates/sim_core/src/mutators/naval_air.rs:162-229`) validates `task_force.sea_hex` (`181`), remaining ship definitions (`184-188`), and destroyed unit `LandHex` coordinates (`206-217`) upfront before `sink_ships_in_task_force` mutates state. |
| `CODE-031` | `DEFERRED` | `HONORED` | Workspace `Cargo.toml` `serde 1.0.229` pin is untouched (`--offline --locked` Cut 1 pin) and deferred alongside `CODE-006` to a separate online dependency refresh; respected by `security#shard-2`. |
| `CODE-032` | `ACCEPTED` | `RESOLVED` | Verified by `security`, `contract_readability`, `runtime_resilience`, and `general` (`shard-2`): `prune_stale_in_dir` (`crates/xtask/src/lib.rs:908-925`, line `919`) now guards with `else if !metadata.is_file() || !expected_keys.contains(relative_path.as_str())`, unlinking non-regular special files at expected output paths before writes. |
| `CODE-033` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `security`, and `general` (`shard-2`): `WorldState::resolve_power_unit_tier` (`crates/sim_core/src/state.rs:406-421`) factors major-power existence and tech-tier resolution across `is_hex_in_airfield_range` and `effective_{ground,naval,air}_stats` (`443, 542, 564, 586`). |
| `CODE-034` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability`, `authenticity`, `runtime_resilience`, and `general` (`shard-2`): `hash_entities` (`crates/sim_core/src/hash.rs:396-405`) delegates to 7 documented per-collection encoder helpers (`232-393`), preserving exact binary SHA-256 framing. |
| `CODE-035` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` and `authenticity#shard-2`: `assemble_task_force` (`395-471`), `disband_task_force` (`603-656`), and `sink_ships_in_task_force` (`668-718`) in `crates/sim_core/src/mutators/naval_air.rs` fit on one screen via `validate_task_force_assembly_ships`, `validate_task_force_disband_target`, and `collect_excess_embarked_units`. |
| `CODE-036` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` and `authenticity#shard-2`: `hex_dyn` and `tf_mut` were renamed to `hex_dynamic`/`hex_dynamic_mut` and `task_force_mut` across `mutators/hexes.rs`, `mutators/ground.rs`, `mutators/naval_air.rs`, and `mutators/turn_lifecycle.rs`. |
| `CODE-037` | `ACCEPTED` | `RESOLVED` | Verified by `contract_readability#shard-2` and `authenticity#shard-2`: `WorldState::align_or_spawn_minor_nation` (`crates/sim_core/src/mutators/command.rs:507-508`) doc comment now documents the returned `Ok(CommandNodeId)`. |

### Pre-Existing (Untouched, Non-Blocking)

* No new `[PRE-EXISTING]` issues were introduced in Iteration 2. Untouched pre-cut `brownfield` readability observations in `crates/scenario_schema/src/validate.rs` noted in Iteration 1 remain non-blocking and excluded from active counts and the verdict.

---

## 3. Recommended Action Plan

1. **Ready to Advance (`APPROVED`)**: All `sim_core` Cut 2 code-critic quality gates pass with `0` Blockers, `0` Majors, `0` Nits, `0` dropouts, and `0` compacted tasks.
2. **Deferred Follow-Up (Outside Cut 2)**: Schedule the workspace-wide online dependency refresh (`CODE-006` `serde_json >= 1.0.157` and `CODE-031` `serde >= 1.0.230`) in a dedicated lockfile-update pass once online registry access is enabled.
