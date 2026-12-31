---
sdd_report_id: CCR-campaign_and_events
sdd_subsystem_id: campaign_and_events
sdd_status: OK
review_dispatch: "rolling; peak 4/4; eligible 5; none"
sdd_code_verdict: APPROVED
active_agents: ["sdd_egm_code_auditor_authenticity", "sdd_egm_code_auditor_runtime_resilience", "sdd_egm_code_auditor_general", "sdd_egm_code_auditor_security", "sdd_egm_code_auditor_contract_readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/campaign_and_events/src/actions.rs", "crates/campaign_and_events/src/capitulation.rs", "crates/campaign_and_events/src/conditions.rs", "crates/campaign_and_events/src/effect_validation.rs", "crates/campaign_and_events/src/headroom.rs", "crates/campaign_and_events/src/hex_search.rs", "crates/campaign_and_events/src/spawning.rs", "crates/campaign_and_events/src/validation.rs"]
iteration: 2
---

# Code Critic Report: `campaign_and_events` (Iteration 2 — Repair Verification)

## 1. Executive Summary

* **Verdict**: `APPROVED` (`sdd_status: OK`)
* **Prior Findings Closed**: **17/17** Iteration 1 findings (`CODE-001`–`CODE-017`, all dispositioned `ACCEPTED`) verified **`RESOLVED`** with concrete current-code and test evidence (**0** `OPEN`, **0** `PARTIAL`, **0** `HONORED`).
* **Active Findings**: **0** `🔴 Blocker`, **2** `🟡 Major`, **1** `🟢 Nit` (**3** deduplicated active findings from 3 raw child findings; **3** in-delta/repair, **0** `[EARLIER-ROUND MISS]`; plus **1** pre-existing non-blocking brownfield observation carried forward from Iteration 1 and excluded from counts and verdict).
* **ReviewDispatch**: `rolling; peak 4/4; eligible 5; none`
* **Pruned Lenses (Pre-Dispatch)**:
  * `sdd_egm_code_auditor_agentic_security`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` §4.3.2 declares `Eval Scope: None` and zero prompt/skill/agent blueprint files are in scope).
  * `sdd_egm_code_auditor_prompt_governance`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` §4.3.2 declares `Eval Scope: None` and zero prompt/skill/agent blueprint files are in scope).
* **Lens Outcomes**:
  * `sdd_egm_code_auditor_authenticity`: `🟢 PASS: Code Authenticity Verified` (`compacted: false`; verified `TestDiff` across 5 modified test files is 100% additive with zero tampering)
  * `sdd_egm_code_auditor_security`: `🟢 PASS: Defensive Security Posture Verified` (`compacted: false`)
  * `sdd_egm_code_auditor_general`: `🟢 PASS: No Defects Demonstrated` (`compacted: false`)
  * `sdd_egm_code_auditor_runtime_resilience`: 1 `🟡 Major` (`compacted: false`)
  * `sdd_egm_code_auditor_contract_readability`: 1 `🟡 Major`, 1 `🟢 Nit` (`compacted: false`)
* **Compaction & Full-Read Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: **8** files audited in `full` mode this round with explicit `compacted: false` across all 5 dispatched critics (`actions.rs`, `capitulation.rs`, `conditions.rs`, `effect_validation.rs`, `headroom.rs`, `hex_search.rs`, `spawning.rs`, `validation.rs`). The remaining **5** target files (`diplomacy.rs`, `events.rs`, `hex_transfer.rs`, `lib.rs`, `victory.rs`) were audited in `delta` mode (excluded from `CleanFullAuditedFiles` per re-audit rollup rules; all 5 retain their Iteration 1 clean mark since zero tasks reported compaction or dropout).

### Key Takeaways

1. **Iteration 1 Blocker and All Majors Fully Closed**: `CODE-001` (`hex_search.rs` skewed-map DoS), `CODE-002` (capitulated-nation ground-unit evacuation), `CODE-003` (early `available_ic` deduction and function split), `CODE-004` (`O(|batch| * H)` capitulation rescan), `CODE-005`–`CODE-007` (missing branch tests), `CODE-008`–`CODE-012` (`AGENTS.md` layout/dedup/doc majors), and `CODE-013`–`CODE-017` (nits) are all verified `RESOLVED`.
2. **Two Non-Blocking Repair-Pass Follow-Ups (`CODE-018`, `CODE-019`)**:
   * `effect_validation.rs::validate_single_static_effect` does not yet call the newly extracted `validate_minor_mobilization_roster` on minor-mobilizing `EventEffect` arms (`DeclareWar` to a minor, `AlignMinor`, `SpawnMinorNation`), leaving a defensive parity gap relative to `actions.rs` if an unvalidated in-memory `StaticScenario` bypasses schema load.
   * Newly added linear fallback helpers in `hex_search.rs` introduce abbreviated names (`min_distance`, `best_dist`, `sec_dist`) that conflict with `AGENTS.md` / default naming rules.
3. **One Optional Cleanup Nit (`CODE-020`)**: `effect_validation::validate_static_nation` and `conditions::validate_known_nation` perform overlapping nation-registry existence lookups.

---

## 2. Findings Matrix

### Active Findings Index

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-018` | 🟡 Major | `runtime_resilience` | `crates/campaign_and_events/src/effect_validation.rs:56-70` | `validate_single_static_effect` omits `validate_minor_mobilization_roster` on minor-mobilizing effects |
| `CODE-019` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/hex_search.rs:107, 120, 135, 149-150, 157` | Abbreviated local variable names in linear fallback search |
| `CODE-020` | 🟢 Nit | `contract_readability` | `crates/campaign_and_events/src/effect_validation.rs:120-156`, `conditions.rs:146-159` | Overlapping nation-existence lookup helpers across two modules |

### [🟡 Major] CODE-018: `validate_single_static_effect` Omits `validate_minor_mobilization_roster` on Minor-Mobilizing Effects
* **Location**: `crates/campaign_and_events/src/effect_validation.rs:56-70` (`validate_single_static_effect`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
        EventEffect::DeclareWar { aggressor, target } => {
            validate_static_major(scenario, aggressor)?;
            validate_static_nation(scenario, target)
        }
        EventEffect::AlignMinor {
            minor_nation,
            controlling_major_power,
        }
        | EventEffect::SpawnMinorNation {
            minor_nation,
            controlling_major_power,
        } => {
            validate_static_minor(scenario, minor_nation)?;
            validate_static_major(scenario, controlling_major_power)
        }
  ```
* **What's Wrong**: While `actions.rs:139` and `actions.rs:276` call `validate_minor_mobilization_roster` during Phase 1 to guarantee zero `WorldState` mutation on error (`CINV-4`), `validate_single_static_effect` does not call it for `DeclareWar` (when `target` is `NationId::Minor`), `AlignMinor`, or `SpawnMinorNation`. If an event, `RespondDecision` option, or expired pending decision triggers one of those effects on a `StaticScenario` whose dormant `minor_mobilization_forces` entry contains an unknown `unit_type_id`, out-of-bounds hex, or non-land hex (for example, an unvalidated in-memory scenario bypassing schema loading), Phase 1 (`prevalidate_campaign_event_pass`, `prevalidate_expired_decisions`, `execute_respond_decision_action`) succeeds and `apply_event_effects` can partially mutate `WorldState` (prior effects, `align_or_spawn_minor_nation`, emitted events) before `spawn_mobilization_roster` returns `Err`. *(Capped at `🟡 Major` because schema-validated scenarios reject bad rosters at load time.)*
* **How to Fix**: Call `validate_minor_mobilization_roster(scenario, id)?` inside `validate_single_static_effect` for `EventEffect::DeclareWar { target: NationId::Minor { id }, .. }`, `EventEffect::AlignMinor { minor_nation, .. }`, and `EventEffect::SpawnMinorNation { minor_nation, .. }`.
* **Tests to Add**: Extend `crates/campaign_and_events/src/unit_tests/static_effects.rs` with invalid dormant-roster cases for `EventEffect::DeclareWar` (minor target), `AlignMinor`, and `SpawnMinorNation` asserting `validate_static_effects` returns `Err(PreconditionFailed)`.

### [🟡 Major] CODE-019: Abbreviated Local Variable Names in `hex_search.rs`
* **Location**: `crates/campaign_and_events/src/hex_search.rs:107, 120, 135, 149-150, 157` (`scan_remaining_hexes_linear`, `scan_remaining_prioritized_linear`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  if distance < min_distance || best.is_some_and(|(best_dist, _)| distance >= best_dist) {
  ...
  if distance < min_distance
      || best_primary.is_some_and(|(best_dist, _)| distance >= best_dist)
  {
      continue;
  }
  ...
  } else if best_secondary.is_none_or(|(sec_dist, _)| distance < sec_dist) {
  ```
* **What's Wrong**: Breaks the `AGENTS.md` / default naming rule ("No dropped vowels and no abbreviations") three or more times in one file (newly added in this repair pass): `best_dist` (`hex_search.rs:120`, `hex_search.rs:150`), `sec_dist` (`hex_search.rs:157`), and `min_distance` (`hex_search.rs:107`, `hex_search.rs:135`, also referenced at `120` and `149`).
* **How to Fix**: Spell out the variable and parameter names in full: `best_distance` (lines 120, 150), `secondary_distance` (line 157), and `minimum_distance` (lines 107, 120, 135, 149).

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-020` | `crates/campaign_and_events/src/effect_validation.rs:120-156`, `crates/campaign_and_events/src/conditions.rs:146-159` | `validate_static_nation` and `validate_known_nation` both check `NationId` membership against `scenario.major_power_defs()` / `scenario.minor_nation_defs()`, returning `PreconditionFailed` with slightly different static message prefixes. | Optionally promote `validate_static_nation` (or a small helper taking a context label) to `pub(crate)` in `effect_validation.rs` and call it from `conditions.rs::validate_known_nation`. |

### Prior-Finding Closure

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :---: | :--- |
| `CODE-001` | `ACCEPTED` | `RESOLVED` | `hex_search.rs:52-60` (`ring_step_within_budget`) enforces `radius <= minor_axis && cumulative_steps + 6 * radius <= total_hexes / 2`, switching to `O(W * H)` `scan_remaining_hexes_linear` / `scan_remaining_prioritized_linear` (`hex_search.rs:104-163`, `176-232`) with overflow-safe `u32`/`u64` bounds. Verified against independent full-grid oracles across `(1, 512)`, `(512, 1)`, `(4, 128)`, and `(128, 4)` in `unit_tests/hex_search.rs:365-550` (`security`, `runtime_resilience`, `general`, `authenticity`). |
| `CODE-002` | `ACCEPTED` | `RESOLVED` | `hex_transfer.rs:320-327` (`evacuate_ground_unit`) checks `is_nation_controller_active` and destroys inactive-nation/controller units before calling `world.controlling_major_power(&owner_nation)?`; `is_ground_evacuation_hex_legal` (`hex_transfer.rs:364-366`) rejects `excluded_nations` and `!is_nation_active(world, &hex_owner)`. Covered by regression tests in `events_and_decisions_engine.rs:1857-2013` and `capitulation_engine.rs:1051-1158` (`general`, `runtime_resilience`, `security`, `authenticity`). |
| `CODE-003` | `ACCEPTED` | `RESOLVED` | `actions.rs:139, 162-324` splits `execute_influence_minor_action` (33 lines) into `InfluenceMinorPlan` (`162-171`), `validate_influence_minor_target` (`175-210`, 36 lines), and `prepare_influence_minor_plan` (`214-288`, 75 lines), calls `validate_minor_mobilization_roster` (`139`, `276`), and commits `set_power_economy` after diplomacy/mobilization (`316-318`). Covered by `influence_minor_rejected_threshold_join_preserves_available_ic_while_valid_neighbor_deducts` in `campaign_action_influence_minor.rs:388-478` (`runtime_resilience`, `contract_readability`, `general`, `security`, `authenticity`). |
| `CODE-004` | `ACCEPTED` | `RESOLVED` | `capitulation.rs:67-93, 513-548` replaces per-nation full-map rescans with a single `O(H)` `bucket_owned_land_hexes_for_batch` pre-pass into `BTreeMap<NationId, Vec<HexId>>` (checked `u32::try_from`, short-circuit when empty, ascending `HexId` order). Covered by `evaluate_capitulations_multi_minor_cascade_emits_canonical_hex_and_capitulation_order` in `capitulation_engine.rs:1209-1269` (`runtime_resilience`, `security`, `general`, `authenticity`). |
| `CODE-005` | `ACCEPTED` | `RESOLVED` | `events.rs:352-390` and `headroom.rs:26-29` are covered by `event_effect_declare_war_on_neutral_minor_aligns_opposing_controller_and_mobilizes`, `event_effect_declare_war_on_minor_aborts_atomically_on_headroom_overflow`, and `event_effect_declare_war_runtime_noops_emit_zero_events_and_preserve_state` in `events_and_decisions_engine.rs:2020-2214` (`authenticity`). |
| `CODE-006` | `ACCEPTED` | `RESOLVED` | Active-controller runtime no-op branches across `AlignMinor`, `SpawnMinorNation`, `SpawnUnit`, `AdjustMorale`, `AdjustMobilization`, and `TransferHexes` (`events.rs:393-544`, `hex_transfer.rs:67-76`) are covered by `evaluate_campaign_events_remaining_runtime_noops_with_active_controllers` in `events_and_decisions_engine.rs:2221-2361` (`authenticity`). |
| `CODE-007` | `ACCEPTED` | `RESOLVED` | Neutral-minor Rule (iii)->(iv) fallthrough (`capitulation.rs:372-383`) is covered by `evaluate_capitulations_skips_neutral_minor_transfer_under_rule_iv_with_other_side_surviving` (`capitulation_engine.rs:1274-1320`); hostile-occupied `FieldHq` evacuation rejection (`hex_transfer.rs:487-500`) is covered by `transfer_hexes_field_hq_skips_friendly_hex_occupied_by_non_friendly_unit` and `transfer_hexes_field_hq_reparents_and_removes_when_sole_friendly_hex_has_hostile_unit` (`events_and_decisions_engine.rs:2365-2467`) (`authenticity`). |
| `CODE-008` | `ACCEPTED` | `RESOLVED` | Split into `headroom.rs:1-102` (`next_entity_seq` headroom only), new `effect_validation.rs:1-200` (static effect and roster validation, tested in `unit_tests/static_effects.rs`), and `spawning.rs:29-73` (`resolve_spawn_command_node` + `is_operational_node_for_power`, tested in `unit_tests/command_node_resolution.rs`), wired in `lib.rs:24, 53-56` (`contract_readability`, `general`, `authenticity`). |
| `CODE-009` | `ACCEPTED` | `RESOLVED` | Deleted `nation_status_required` from `conditions.rs`; lines `8, 196, 200, 227` reuse `diplomacy::nation_status_or_error` (`contract_readability`, `general`, `authenticity`). |
| `CODE-010` | `ACCEPTED` | `RESOLVED` | `capitulation.rs:117-291` splits `build_capitulation_batch` (33 lines) into `collect_eligible_majors` (`152-176`), `collect_eligible_minors` (`179-219`), and `build_batch_entry` (`222-291`) (`contract_readability`, `general`, `authenticity`). |
| `CODE-011` | `ACCEPTED` | `RESOLVED` | `validation.rs:80-189` splits `validate_declare_war` (11 lines) into `validate_declare_war_major` (`93-123`) and `validate_declare_war_minor` (`126-189`) (`contract_readability`, `general`, `authenticity`). |
| `CODE-012` | `ACCEPTED` | `RESOLVED` | `victory.rs:10-24` documents `is_end_of_round`, `turn >= calendar.max_rounds`, `PlayableSide::Allies` tiebreak on exact VP ties and double-extinction, all `VictoryOutcome` fields, `DomainEvent::VictoryTriggered`, and idempotence (`contract_readability`, `general`, `authenticity`). |
| `CODE-013` | `ACCEPTED` | `RESOLVED` | `HexCaptured` `has_port: true` / `has_airfield: true` flags (`hex_transfer.rs:126-143`) asserted in `events_and_decisions_engine.rs:2471-2510` and `capitulation_engine.rs:1182-1236`; `SetDecisionFlag { value: false }` clearing (`events.rs:312-314`) asserted in `set_decision_flag_false_clears_previously_set_flag` (`events_and_decisions_engine.rs:2514-2574`) (`authenticity`). |
| `CODE-014` | `ACCEPTED` | `RESOLVED` | Centralized `is_major_power_active` (`diplomacy.rs:50-56`), `is_nation_active` (`59-68`), and `escalate_minor_belligerency_with_events` (`217-237`), narrowed `flip_minor_belligerent_with_events` to private `fn` (`241-274`), deleted duplicates in `events.rs` and `hex_transfer.rs`, and reused `resolve_hex_owner` / `resolve_playable_side` across `conditions.rs:224, 252` and `spawning.rs:291` (`contract_readability`, `general`, `authenticity`). |
| `CODE-015` | `ACCEPTED` | `RESOLVED` | `actions.rs:31-33` documents `ic_spent == 0` outside `InfluenceMinor` and exact deducted spend for `InfluenceMinor`; `events.rs:112-114` documents empty `triggered_events` and `registered_decisions` on timeout resolution (`contract_readability`, `general`, `authenticity`). |
| `CODE-016` | `ACCEPTED` | `RESOLVED` | `capitulation.rs:372, 386` spells out `the capitulating nation's own side` and `task-force`; `headroom.rs:95` narrows `widen_usize_to_u128` to private `fn` (`contract_readability`, `general`, `authenticity`). |
| `CODE-017` | `ACCEPTED` | `RESOLVED` | `spawning.rs:99-231` extracts `spawn_ground_unit_from_def`, `spawn_port_ship_from_def`, and `spawn_air_wing_from_def`; `conditions.rs:32-159` extracts `validate_hex_controlled_by_condition`, `validate_decision_flag_key`, `validate_alignment_condition`, `validate_turn_at_least`, and `validate_known_nation` (`contract_readability`, `general`, `authenticity`). |

### Pre-Existing (Untouched, Non-Blocking)

* **`Cargo.toml:13` (`[workspace.dependencies].serde_json = "1.0.154"`)** — *Carried forward from Iteration 1 | Lens: `security` | `CutFileOrigin: "brownfield"` | Excluded from active counts and verdict*:
  * Not in Iteration 2 `TargetProductionFiles`; `campaign_and_events` does not directly depend on or call `serde_json`.
  * Version `1.0.154` is affected by `RUSTSEC-2026-0650`, `RUSTSEC-2026-0649`, and `RUSTSEC-2026-0659`; upgrade `[workspace.dependencies].serde_json` to `>= "1.0.157"` in a workspace dependency maintenance pass.

---

## 3. Recommended Action Plan

1. **Optional Cleanup Before Merge (Zero Blockers)**:
   * **`CODE-018` (`🟡 Major`)**: Add `validate_minor_mobilization_roster` calls inside `effect_validation.rs::validate_single_static_effect` for `DeclareWar` (minor target), `AlignMinor`, and `SpawnMinorNation` (plus unit tests in `unit_tests/static_effects.rs`) so Phase-1 parity holds even for unvalidated in-memory scenarios.
   * **`CODE-019` (`🟡 Major`)**: Rename `min_distance` -> `minimum_distance`, `best_dist` -> `best_distance`, and `sec_dist` -> `secondary_distance` in `hex_search.rs:107, 120, 135, 149-150, 157` to satisfy `AGENTS.md` naming rules.
   * **`CODE-020` (`🟢 Nit`)**: Optionally share `effect_validation::validate_static_nation` with `conditions::validate_known_nation`.
2. **Pre-Existing Workspace Maintenance**: Upgrade `[workspace.dependencies].serde_json` to `>= "1.0.157"` outside Cut 9.
3. **Final Verification Gate**: Because `Verdict` is `APPROVED` (`BlockerCount == 0`), Cut 9 is cleared to advance (or apply the quick `CODE-018`/`CODE-019` polish first and re-run clippy/tests).
