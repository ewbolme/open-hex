---
sdd_report_id: TAR-campaign_and_events
sdd_subsystem_id: campaign_and_events
review_dispatch: "rolling; peak 4/4; eligible 4; none"
test_audit_verdict: APPROVED
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["crates/campaign_and_events/src/unit_tests/calendar.rs", "crates/campaign_and_events/src/unit_tests/command_node_resolution.rs", "crates/campaign_and_events/src/unit_tests/mod.rs", "crates/campaign_and_events/src/unit_tests/static_effects.rs", "crates/campaign_and_events/tests/campaign_action_influence_minor.rs", "crates/campaign_and_events/tests/campaign_action_respond_decision.rs", "crates/campaign_and_events/tests/campaign_action_validator.rs", "crates/campaign_and_events/tests/campaign_actions_validation_and_war.rs", "crates/campaign_and_events/tests/capitulation_engine.rs", "crates/campaign_and_events/tests/common/mod.rs", "crates/campaign_and_events/tests/common/sandbox_fixture.rs", "crates/campaign_and_events/tests/condition_evaluator.rs", "crates/campaign_and_events/tests/error_conversion.rs", "crates/campaign_and_events/tests/events_and_decisions_engine.rs", "crates/campaign_and_events/tests/fow_event_annotation.rs", "crates/campaign_and_events/tests/victory_engine.rs", "crates/campaign_and_events/tests/wasm_parity.rs"]
---

# Test Audit Report — `campaign_and_events` (Iteration 2)

## Audit Summary

* **Verdict**: `APPROVED` (`0` 🔴 Blocker, `10` 🟡 Major, `6` 🟢 Nit) — zero Blockers and zero spec conflicts remain; Major/Nit items are recorded for optional follow-up polish without blocking Green implementation.
* **Review Dispatch**: `rolling; peak 4/4; eligible 4; none`
* **Design Contract**: `docs/openspec/specs/campaign_and_events/design.md` (`Eval Scope: None`)
* **Repository Rules**: `AGENTS.md` (plus `DefaultRules` for `sdd_egm_code_auditor_test_maintainability`)
* **Zero-Test Guardrail**: Passed (`17` unit/integration test files present; zero `eval`-tier deliverables declared)
* **Prior-Finding Closure (Iteration 1 -> Iteration 2)**: `27` `RESOLVED`, `5` `PARTIAL` (`TEST-001`, `TEST-010`, `TEST-012`, `TEST-015`, `TEST-022`), `0` `OPEN`.
* **Active Finding Origin Breakdown**:
  * **In-delta / partial prior-repair findings (`5` Major, `1` Nit)**: `TEST-001`, `TEST-002`, `TEST-005`, `TEST-009` (new duplication from Iter 1 repair), `TEST-010`, and `TEST-011`.
  * **`[EARLIER-ROUND MISS]` active findings (`5` Major, `5` Nit)**: `TEST-003`, `TEST-004`, `TEST-006`, `TEST-007` (partial `TEST-015` no-ops plus missed event oracles), `TEST-008`, and `TEST-012`–`TEST-016`.
  * **Pre-existing (pre-cut legacy, non-blocking)**: `0` (all `17` target test files are `new_in_cut`).
* **Compaction & Clean Full-Audit Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: all `17` target test files (every file audited in `full` mode by all 4 dispatched auditors, each explicitly reporting `compacted: false`).
* **Dispatched Auditors (all completed, `compacted: false`)**:
  * `sdd_egm_code_auditor_test_rigor` (`0` Blocker, `8` Major, `3` Nit)
  * `sdd_egm_code_auditor_test_maintainability` (`0` Blocker, `2` Major, `2` Nit; strictly capped at 🟡 Major / 🟢 Nit)
  * `sdd_egm_code_auditor_test_fidelity` (`🟢 PASS`)
  * `sdd_egm_code_auditor_practical_verification` (`0` Blocker, `0` Major, `1` Nit)
* **Pruned Auditors**:
  * `sdd_egm_code_auditor_eval_rigor`: 🟢 FAST_PASS: No eval files to audit

## Summary Index

| ID | Severity | Auditor(s) | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| TEST-001 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:291-404` | `GrantResources` zero-material stripping and non-saturating grant never executed |
| TEST-002 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:234-284` | `SetBelligerent` no-ops omit unspawned/unaligned minors and mask capitulated targets |
| TEST-003 | 🟡 Major | `test_rigor` | `tests/condition_evaluator.rs:50-394,471-632` | `evaluate_condition` omits `NationId` arms and `All`/`Any` diagonal pairs |
| TEST-004 | 🟡 Major | `test_rigor` | `tests/capitulation_engine.rs:209-295,448-477` | `HexCaptured` `has_port` and `has_airfield` flags never asserted true |
| TEST-005 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:1012-1214` | `TransferHexes` omits intra-effect duplicates, survivor check, and nearest-hex oracle |
| TEST-006 | 🟡 Major | `test_rigor` | `tests/capitulation_engine.rs:448-549` | `evaluate_capitulations` Conqueror Rule (iii) side isolation is untested |
| TEST-007 | 🟡 Major | `test_rigor` | `tests/events_and_decisions_engine.rs:291-404,542-642` | `AlignMinor`/`DeclareWar` lack event oracles and extra runtime no-op branches |
| TEST-008 | 🟡 Major | `test_rigor` | `tests/campaign_action_validator.rs:145-225` | Precedence table omits `InvalidTarget` over `RuleViolation` and `NotOwnedByActivePower` |
| TEST-009 | 🟡 Major | `test_maintainability` | `tests/campaign_actions_validation_and_war.rs:52-67` | `add_italy_minor_croatia` helper copied across two sibling test files |
| TEST-010 | 🟡 Major | `test_maintainability` | `tests/events_and_decisions_engine.rs:1426-1551` | Headroom exclusion and calendar overflow bundled in one test |
| TEST-011 | 🟢 Nit | `practical_verification` | `tests/wasm_parity.rs:27-28,96-149,329-339` | `wasm_parity.rs` pins only final hash, omitting intermediate phase digests |
| TEST-012 | 🟢 Nit | `test_rigor` | `tests/campaign_actions_validation_and_war.rs:333-525` | Neutral `DeclareWar` omits `MAX_THEATERS-1` and capitulated lower-ID skip |
| TEST-013 | 🟢 Nit | `test_rigor` | `tests/events_and_decisions_engine.rs:337-341,915-919` | `SetDecisionFlag` false clearing untested; stale `spawn_unit` doc comment |
| TEST-014 | 🟢 Nit | `test_rigor` | `tests/capitulation_engine.rs:209-295` | Capitulation omits surviving-power attachment and decision preservation control |
| TEST-015 | 🟢 Nit | `test_maintainability` | `tests/events_and_decisions_engine.rs:1223-1237,1307-1319` | Duplicated German-hex collection loop in `events_and_decisions_engine.rs` |
| TEST-016 | 🟢 Nit | `test_maintainability` | `tests/victory_engine.rs:156-234` | Four `max_rounds` victory cases unrolled instead of table-driven |

---

## Major Findings

### [🟡 Major] TEST-001: `GrantResources` Runtime Zero-Material Stripping and Non-Saturating Material Additions Never Executed (Prior `TEST-015` Partial)
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:291-404` (`evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
                EventEffect::GrantResources {
                    major_power: slug("uk"),
                    materials: material_map(&[("steel", 1_000)]),
                    fuel: 1_000,
                    manpower: 1_000,
                },
  ```
* **Coverage Gap**:
  1. Prior finding `TEST-015` requested coverage for `design.md` §2.3.3 #10's zero-material stripping rule (`saturating-add non-negative materials (stripping zero entries)`). A `0` entry was added only to `src/unit_tests/static_effects.rs:86` (which calls `validate_static_effects`, not runtime execution).
  2. Across all runtime tests (`events_and_decisions_engine.rs:342-348, 607-612`; `wasm_parity.rs:68-73`), `GrantResources` is never executed with a `0`-quantity material or a non-saturating positive material grant (`steel` is seeded at `MAX_JS_SAFE_INT - 5`, saturating to `MAX_JS_SAFE_INT`). An implementation that inserts `0`-quantity entries into `PowerEconomyState.materials` or unconditionally sets granted materials to `MAX_JS_SAFE_INT` passes the entire suite.
* **Recommended Tests**:
  1. In `evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation`, include both a zero-quantity material (e.g., `("aluminum", 0)`) and a non-saturating positive material (e.g., `("rubber", 25)` or `("raw_materials", 30)`) in `GrantResources.materials`.
  2. Assert `!uk_economy.materials.contains_key("aluminum")` (stripped) and exact arithmetic addition for the non-saturating material alongside `steel == MAX_JS_SAFE_INT`.

### [🟡 Major] TEST-002: `SetBelligerent` Runtime No-Ops Omit Unspawned/Unaligned Minors and Mask Capitulated Targets (Prior `TEST-001` Partial)
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:234-284` (`set_belligerent_graceful_noops_emit_no_events_and_preserve_state`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
                EventEffect::SetBelligerent {
                    nation: major_nation("france"),
                    belligerent: true,
                },
                EventEffect::SetBelligerent {
                    nation: minor_nation("belgium"),
                    belligerent: true,
                },
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.3 #1 defines five runtime graceful no-op conditions for `EventEffect::SetBelligerent`: `unspawned`, `capitulated`, `already belligerent`, `unaligned minor`, and `aligned minor whose controlling_major_power is capitulated`. Unspawned `poland` and unaligned `norway` are never passed to `SetBelligerent` at runtime (`static_effects.rs:53-60` only runs Phase-1 static checks), so failing to no-op on unspawned or unaligned minors passes green.
  2. Capitulated targets `france` and `belgium` both start with `initial_belligerent: true` (`sandbox_fixture.rs:433, 1136`), masking the `!capitulated` guard behind the `already belligerent` early return.
* **Recommended Tests**:
  1. Add `minor_nation("norway")` (unaligned), `minor_nation("poland")` (unspawned), and non-belligerent capitulated `major_nation("italy")` (plus a non-belligerent capitulated minor) to `set_belligerent_graceful_noops_emit_no_events_and_preserve_state`.
  2. Assert zero emitted events and `!belligerent` on `norway`, `poland`, `italy`, and `albania`.

### [🟡 Major] TEST-003: `[EARLIER-ROUND MISS]` `evaluate_condition` Leaves One `NationId` Arm Unverified Across Three Variants and Misses `All`/`Any` Diagonal Pairs
* **Location**: `crates/campaign_and_events/tests/condition_evaluator.rs:50-394,471-632` (`evaluate_condition_evaluates_all_ten_variants_across_true_and_false_states`, `evaluate_condition_rejects_malformed_ast_ids_bounds_keys_and_dates`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "NationBelligerent unspawned Poland",
            ConditionExpr::NationBelligerent {
                nation: minor_nation("poland"),
            },
            false,
        ),
        (
            "NationCapitulated capitulated Belgium",
            ConditionExpr::NationCapitulated {
                nation: minor_nation("belgium"),
            },
            true,
        ),
  ```
* **Coverage Gap**:
  1. `HexControlledBy` only asserts `true` for a major-owned hex (`uk` at `(0, 0)`); its sole minor-owned hex `(1, 2)` is capitulated `belgium` (`false`). Hardcoding `NationId::Minor { .. } => Ok(false)` passes green.
  2. `NationBelligerent` only asserts `true` for `major("uk")` and tests `minor("poland")` (`false`) plus unknown `major`. Hardcoding `NationId::Minor { .. } => Ok(false)` passes green.
  3. `NationCapitulated` never passes any `NationId::Major` (active, capitulated, or unknown). Hardcoding `NationId::Major { .. } => Ok(false)` passes green.
  4. `All` lacks `(false, false) -> false` and `Any` lacks `(true, true) -> true`, allowing XNOR/XOR combinator mutations to pass.
* **Recommended Tests**:
  1. Add active minor `HexControlledBy` (`canada` at `(0, 2)` -> `true`, `norway` at `(0, 4)` on `"neutral_norway"` -> `true`).
  2. Add `NationBelligerent` for belligerent `minor("canada")` (`true`), spawned non-belligerent `minor("norway")` (`false`), and unknown `minor`.
  3. Add `NationCapitulated` for active `major("uk")` (`false`), capitulated `major` (`true`), and unknown `major`, plus `All([false, false]) -> false` and `Any([true, true]) -> true`.

### [🟡 Major] TEST-004: `[EARLIER-ROUND MISS]` `DomainEvent::HexCaptured` `has_port` and `has_airfield` Routing Flags Never Asserted `true`
* **Location**: `crates/campaign_and_events/tests/capitulation_engine.rs:209-295,448-477` and `crates/campaign_and_events/tests/events_and_decisions_engine.rs:1012-1135,1141-1214`
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert!(report.events.iter().any(|event| matches!(
        event,
        DomainEvent::HexCaptured {
            hex,
            new_owner,
            ..
        } if *hex == HexCoord::new(1, 4) && *new_owner == major_nation("germany")
    )));
  ```
* **Coverage Gap**:
  1. `design.md` §2.1 and §2.3.3 #5 pin `HexCaptured { hex, old_owner, new_owner, has_port: static_hex.port_level > 0, has_airfield: static_hex.airfield_level > 0 }` as the cross-cut trigger for `turn_engine` -> `naval_and_air_ops::reconcile_captured_facility`.
  2. Across the entire suite, the only assertions inspecting `has_port`/`has_airfield` are on `(11, 5)` and `(10, 4)` (`events_and_decisions_engine.rs:716-739`), where both flags are `false`. Every other `HexCaptured` check asserts only `events.len()` or wildcards `..`—even on Norway's port `(1, 4)` (`port_level: 1`) and UK/Canada airfields/ports (`(0, 0)`, `(0, 2)`, `(5, 5)`). Hardcoding `has_port: false, has_airfield: false` in both `TransferHexes` and `evaluate_capitulations` passes green.
* **Recommended Tests**:
  1. Assert full `DomainEvent::HexCaptured` fields—including `old_owner`, `has_port: true` on port hexes (e.g., Norway `(1, 4)` / UK `(5, 5)`), and `has_airfield: true` on airfield hexes (e.g., Canada `(0, 2)` / Germany `(11, 0)`)—in both `capitulation_engine.rs` and `events_and_decisions_engine.rs`.

### [🟡 Major] TEST-005: `TransferHexes` Omits Intra-Effect Duplicates, `germany_infantry_2` Survival, and Nearest-Hex Ground Evacuation Oracle (Prior `TEST-012` Partial)
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:1012-1214` (`transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply`, `transfer_hexes_preserves_friendly_assets_and_skips_same_owner_or_inactive_recipients`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert!(matches!(
        relocated_unit_1.location,
        GroundUnitLocation::LandHex { hex }
            if hex != sandbox_hex_id(9, 1)
                && hex != sandbox_hex_id(10, 1)
                && hex != sandbox_hex_id(10, 2)
    ));
  ```
* **Coverage Gap**:
  1. `transfer_hexes_preserves_friendly_assets_and_skips_same_owner_or_inactive_recipients` repeats `(1, 1)` only in a *second* `TransferHexes` effect (lines 1152-1161) rather than inside a single `TransferHexes { hexes: vec![(1, 1), (1, 1), (2, 1)] }` slice. Failing to deduplicate within Sub-pass A before committing ownership would emit duplicate `HexCaptured` events and still pass.
  2. `germany_infantry_2` is spawned on `(10, 2)` (line 1037) and never asserted on after transfer—destroying it passes `verify_cinv6()` and all assertions.
  3. Across the suite, ground-unit evacuation tests either leave only one free hex or assert only `hex != transferred_hexes`, so evacuating to the farthest hex or maximum `HexId` instead of minimizing `(sim_core::hex_distance, candidate_hex_id)` passes green.
* **Recommended Tests**:
  1. Duplicate `(1, 1)` within the first `TransferHexes.hexes` slice and keep asserting `report.events.len() == 2`.
  2. In `transfer_hexes_two_sub_pass_evacuates_units_colocated_hqs_attachments_and_resets_supply`, assert the exact `(hex_distance, HexId)`-minimal evacuated destination for both `germany_infantry_1` (distance-1 lowest `HexId` `(9, 0)`) and `germany_infantry_2` (distance-1 lowest `HexId` `(11, 1)`).

### [🟡 Major] TEST-006: `[EARLIER-ROUND MISS]` `evaluate_capitulations` Conqueror Selection Rule (iii) Side Isolation Is Untested
* **Location**: `crates/campaign_and_events/tests/capitulation_engine.rs:448-549` (`evaluate_capitulations_collapses_unaligned_neutral_under_capital_occupation`, `evaluate_capitulations_falls_back_to_surviving_allied_major_when_opposing_side_eliminated`, `evaluate_capitulations_skips_hex_transfers_on_double_extinction`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    assert!(
        report
            .events
            .iter()
            .all(|event| matches!(event, DomainEvent::NationCapitulated { .. })),
        "double extinction must skip hex transfers and emit zero HexCaptured events"
    );
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.4 defines Conqueror Selection Rule (iii) as `the lowest surviving allied major on C's own side`, else (iv) `None` `(e.g., double-extinction or an unaligned neutral whose victor_side has no surviving major powers)`.
  2. Currently `rule_iii` (line 482) has `usa` as the sole surviving major, `double_extinction` (line 513) has zero surviving majors, and `unaligned_neutral` (line 448) has surviving `germany` matching Rule (i). Omitting the `major.side_id == c.side_id` filter in Rule (iii) passes 100% of tests yet would erroneously hand unaligned neutral `norway`'s hexes to surviving `uk` if `germany` collapses simultaneously.
* **Recommended Tests**:
  1. Add a case where `germany` occupies Oslo `(0, 4)`, `norway` drops to morale `3_000`, and `germany` simultaneously drops to morale `0` while `uk`/`usa` survive.
  2. Assert both `norway` and `germany` capitulate, `germany`'s hexes transfer to `uk`, and `norway`'s remaining hex `(1, 4)` stays owned by `norway` with zero `HexCaptured` event for `(1, 4)`.

### [🟡 Major] TEST-007: `[EARLIER-ROUND MISS]` `EventEffect::AlignMinor` & `DeclareWar` Lack Event/Mobilization Oracles and Extra Runtime No-Op Branches (Also `TEST-015` Partial)
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:291-404,542-642` (`evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation`, `evaluate_campaign_events_runtime_graceful_noops_preserve_state_without_error`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
    let report = evaluate_campaign_events(&mut world).expect("gauges and aid event");
    assert_eq!(report.triggered_events, vec![slug("ev_gauges_and_aid")]);
    assert!(world.diplomacy_weather().major_powers["usa"].belligerent);
    assert_eq!(
        world.diplomacy_weather().minor_nations["norway"].controlling_major_power,
        Some(slug("uk"))
    );
  ```
* **Coverage Gap**:
  1. `evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation` never inspects `report.events` and does not seed `minor_mobilization_forces` for `norway`. An `EventEffect::AlignMinor` skipping `MinorAligned`/`WarEntered` or dormant mobilization, or an `EventEffect::DeclareWar` omitting `WarEntered` for `usa`, passes green.
  2. `evaluate_campaign_events_runtime_graceful_noops_preserve_state_without_error` tests only capitulated-controller no-ops for `AlignMinor` and `SpawnMinorNation`, leaving already-aligned/spawnable/capitulated-target `AlignMinor`, non-spawnable/already-spawned `SpawnMinorNation`, and unaligned-minor (`norway`) `SpawnUnit` no-ops unexercised.
* **Recommended Tests**:
  1. Seed dormant forces for `norway` in `evaluate_campaign_events_applies_diplomacy_gauges_and_grant_resources_saturation` and assert exact `report.events` (`MinorAligned`, `WarEntered(norway)`, `WarEntered(usa)`) plus Norway's mobilized ground unit.
  2. Expand `evaluate_campaign_events_runtime_graceful_noops_preserve_state_without_error` to cover `AlignMinor` on already-aligned `canada` and `spawnable_midgame` `poland`, `SpawnMinorNation` on non-spawnable `norway`, and `SpawnUnit` on unaligned `norway`.

### [🟡 Major] TEST-008: `[EARLIER-ROUND MISS]` `CampaignActionValidator` Precedence Table Omits `InvalidTarget` Ahead of `RuleViolation` and `NotOwnedByActivePower`
* **Location**: `crates/campaign_and_events/tests/campaign_action_validator.rs:145-225` (`campaign_action_validator_and_executor_enforce_error_precedence_table`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_rigor`
* **Verbatim Evidence**:
  ```rust
        (
            "InvalidTarget unknown minor beats InsufficientResources (500 > 5 IC)",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("unknown_minor"),
                ic_spend: safe_i64(500),
            },
            ValidationErrorCode::InvalidTarget,
            CampaignErrorCode::PreconditionFailed,
        ),
  ```
* **Coverage Gap**:
  1. `design.md` §2.3.2 pins the exact `ValidationErrorCode` evaluation order: `MatchEnded -> NotActivePower -> DomainNotSupported -> InvalidTarget -> RuleViolation -> NotOwnedByActivePower -> InsufficientResources`.
  2. Every unknown-minor `InfluenceMinor` test uses positive `ic_spend` (`5` or `500`), so checking `ic_spend < 1` (`RuleViolation`) ahead of `minor_nation_id` existence (`InvalidTarget`) passes green.
  3. The sole unknown-`option_id` `RespondDecision` test (`campaign_action_respond_decision.rs:265`) targets an actively pending `uk` event, so checking `pending_decision_owner` (`RuleViolation` / `NotOwnedByActivePower`) ahead of `option_id` existence (`InvalidTarget`) passes green.
* **Recommended Tests**:
  1. Add `InfluenceMinor { minor_nation_id: "unknown_minor", ic_spend: 0 }` asserting `InvalidTarget` beats `RuleViolation`.
  2. Add `RespondDecision { event_id: "ev_usa_prompt", option_id: "unknown_option" }` asserting `InvalidTarget` beats `NotOwnedByActivePower` (and an untriggered event with `"unknown_option"` asserting `InvalidTarget` beats `RuleViolation`).

### [🟡 Major] TEST-009: Duplicated `add_italy_minor_croatia` Helper Across Sibling Integration Test Files
* **Location**: `crates/campaign_and_events/tests/campaign_actions_validation_and_war.rs:52-67` and `crates/campaign_and_events/tests/events_and_decisions_engine.rs:31-46` (`add_italy_minor_croatia`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
  fn add_italy_minor_croatia(bundle: &mut sim_core::ScenarioBundle, initial_belligerent: bool) {
      add_aligned_minor(
          bundle,
          AlignedMinorParameters {
              minor_slug: "croatia",
  ```
* **What's Wrong**:
  1. Identical 16-line `add_italy_minor_croatia` helper definitions were copied into both `campaign_actions_validation_and_war.rs:52-67` and `events_and_decisions_engine.rs:31-46` instead of living once in `tests/common/sandbox_fixture.rs` alongside `add_italy_minor_albania`.
  2. This breaches `AGENTS.md` Layout rules ("Code used by more than one module lives in a shared module. Never copy a helper.") and risks fixture drift if Croatia's capital coordinate or default command node changes.
* **How to Fix**:
  1. Move `add_italy_minor_croatia` into `crates/campaign_and_events/tests/common/sandbox_fixture.rs` immediately after `add_italy_minor_albania`, re-export it from `crates/campaign_and_events/tests/common/mod.rs`, and import it from `common` in both test files.

### [🟡 Major] TEST-010: Multi-Behavior Test Bundling Headroom-Exclusion and Calendar-Overflow Scenarios (Prior `TEST-022` Partial)
* **Location**: `crates/campaign_and_events/tests/events_and_decisions_engine.rs:1426-1551` (`evaluate_campaign_events_enforces_pass_wide_headroom_exclusion_and_calendar_overflow_guard`)
* **Auditor(s)**: `sdd_egm_code_auditor_test_maintainability`
* **Verbatim Evidence**:
  ```rust
      // Upfront calendar overflow check fails atomically before applying TurnAtLeast effects.
      let mut calendar_bundle = campaign_sandbox_bundle();
      calendar_bundle.meta.calendar.start_year = 9_999;
      calendar_bundle.meta.calendar.days_per_round = u16::MAX;
  ```
* **What's Wrong**:
  1. Lines `1426-1522` construct a 4-event bundle verifying pass-wide `next_entity_seq` headroom exclusion across fired/pending events and decision options; lines `1524-1550` build a completely separate `calendar_bundle` with `start_year = 9_999` and `turn = u32::MAX` to test the upfront calendar overflow guard.
  2. This leaves prior finding `TEST-022` partially open and breaches `AGENTS.md` Tests/Layout rules ("One behavior per test" and "Keep functions short enough to read on one screen").
* **How to Fix**:
  1. Split lines `1524-1550` into a standalone `evaluate_campaign_events_aborts_atomically_on_calendar_overflow` test function and narrow the existing test name and doc comment to pass-wide `next_entity_seq` headroom exclusion.

---

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| TEST-011 | `tests/wasm_parity.rs:27-28,96-149,329-339` | Pins only final `EXPECTED_FINAL_WORLD_HASH_HEX`; overwritten intermediate states (`hashes[1]` alignment, `hashes[2]` `dyn_u_1`, `hashes[3]` pending decision) check only same-target repeatability, and cross-target execution awaits Step 4c (`practical_verification`; `TEST-010` partial). | Replace scalar literal with 7-element `EXPECTED_PLAYTHROUGH_HASHES_HEX: [&str; 7]` (keeping the independent oracle) and verify all 7 digests match across native `x86_64` and `wasm32-unknown-unknown` in Step 4c. |
| TEST-012 | `tests/campaign_actions_validation_and_war.rs:333-525` | `MAX_THEATERS_PER_POWER` fallback tests `1` and cap, omitting `MAX_THEATERS_PER_POWER - 1`; neutral `DeclareWar` never skips a capitulated lower-ID opposing major (`germany` out while `italy` survives) (`test_rigor`). | Add a `MAX_THEATERS_PER_POWER - 1` assertion verifying `minor_theater_norway` is created, and a case where `germany` is capitulated and `italy` is chosen. |
| TEST-013 | `tests/events_and_decisions_engine.rs:337-341,915-919` | Every `SetDecisionFlag` passes `value: true` (hardcoding `true` passes); doc comment on `spawn_unit_resolves_minor_owner_default_and_handles_air_wing_spawn_and_skip` claims removed-`FieldHq` fallback on `canada`, which its body omits (`test_rigor`). | Add one `SetDecisionFlag { flag, value: false }` clearing a `true` flag, and either add the `canada` removed-`FieldHq` spawn case or align the doc comment. |
| TEST-014 | `tests/capitulation_engine.rs:209-295` | Only UK owns a `fixed_attachment` and `pending_decision`, so clearing all attachments/decisions without filtering `owner == C` passes (`test_rigor`). | Seed one surviving `germany` fixed attachment on `(11, 0)` and one `germany` pending decision, asserting both remain intact after UK capitulates. |
| TEST-015 | `tests/events_and_decisions_engine.rs:1223-1237,1307-1319` | Duplicates the `SANDBOX_HEIGHT` x `SANDBOX_WIDTH` German-hex collection loop differing only in an excluded coordinate slice (`test_maintainability`). | Extract local `collect_power_hexes_except(bundle, owner_slug, keep_coords)` and call it from both tests. |
| TEST-016 | `tests/victory_engine.rs:156-234` | Unrolls four parallel `max_rounds` setup/advance/evaluate/assert blocks instead of a table-driven loop (`AGENTS.md`) (`test_maintainability`). | Fold all four cases into a single table executed in one loop. |

---

### Prior-Finding Closure

| Prior ID | Status | Evidence |
| :--- | :---: | :--- |
| TEST-001 | `PARTIAL` | Propagation fixed (`tests/events_and_decisions_engine.rs:178-229`; `test_fidelity` marked `RESOLVED` on decoupling), but no-ops omit unspawned/unaligned minors and mask capitulated targets (`:234-284`; Iter 2 `TEST-002`). |
| TEST-002 | `RESOLVED` | `tests/condition_evaluator.rs:50-394,404-415,637-681` covers `All`/`Any` off-diagonal pairs, strict `>=`, and depth 8/9 across `Not`/`All`/`Any`. |
| TEST-003 | `RESOLVED` | `tests/campaign_action_respond_decision.rs:64-179` covers non-default `opt_alpha`, re-answering, and un-triggered own/same-side rejection; `tests/events_and_decisions_engine.rs:1594-1643` verifies non-first timeout default `opt_beta`. |
| TEST-004 | `RESOLVED` | `tests/capitulation_engine.rs:88-100,135-203` covers `1_500 < 2_000` occupied capital and intact/non-enemy low-morale controls. |
| TEST-005 | `RESOLVED` | `tests/victory_engine.rs:38-63,179-197` covers partial Allies/Axis capitulation and `turn == max_rounds + 1`. |
| TEST-006 | `RESOLVED` | `tests/campaign_actions_validation_and_war.rs:72-223,333-484` isolates capitulation guards, tests `(true, false)` belligerency, and checks belligerent-first `opposing_controller` selection. |
| TEST-007 | `RESOLVED` | `tests/campaign_action_influence_minor.rs:237-304` verifies Axis stays unaligned at `-9_950` and joins at `-10_000`. |
| TEST-008 | `RESOLVED` | `tests/events_and_decisions_engine.rs:410-536` verifies `one_shot: false` promptless and decision events re-fire across passes 1–3. |
| TEST-009 | `RESOLVED` | `tests/campaign_action_validator.rs:145-209` sets `available_ic = 5` with `ic_spend = 500` so `InsufficientResources` is genuinely activated beneath `InvalidTarget`/`RuleViolation`. |
| TEST-010 | `PARTIAL` | `tests/wasm_parity.rs:27-28,311-340` pins `EXPECTED_FINAL_WORLD_HASH_HEX` (`test_fidelity` marked `RESOLVED` on oracle fidelity), but 6 overwritten intermediate phase hashes remain same-target only and Step 4c cross-target execution is pending (`practical_verification`; Iter 2 `TEST-011`). |
| TEST-011 | `RESOLVED` | `tests/condition_evaluator.rs:367-390` passes `None` explicitly and asserts `.alignment.is_none()`. |
| TEST-012 | `PARTIAL` | Friendly transfers, HQ priority/stacking, and destroyed-unit check fixed (`tests/events_and_decisions_engine.rs:1141-1420`), but intra-effect duplicates, `germany_infantry_2` survival, and nearest-hex oracle remain open (Iter 2 `TEST-005`). |
| TEST-013 | `RESOLVED` | `src/unit_tests/command_node_resolution.rs:138-251` and `tests/events_and_decisions_engine.rs:919-1005` cover foreign `FieldHq` filtering, minor `owner_default`, air-wing spawn, and zero-airfield skip. |
| TEST-014 | `RESOLVED` | `tests/events_and_decisions_engine.rs:1426-1551,1648-1696` covers pass-wide headroom exclusion, upfront calendar overflow, and timeout `TriggerVictory` halt. |
| TEST-015 | `PARTIAL` | Non-clamping `AdjustMobilization`, unknown `SpawnMinorNation` controller, and initial no-ops fixed (`static_effects.rs:148-154`; `events_and_decisions_engine.rs:321-336,542-642`), but runtime `GrantResources` zero-material stripping/non-saturating addition and several no-op branches remain unexecuted (Iter 2 `TEST-001`, `TEST-007`). |
| TEST-016 | `RESOLVED` | `tests/capitulation_engine.rs:383-477,637-725` covers unmasked Rules (i)/(ii), neutral collapse, and Phase 2b-ii `FieldHq` evacuation order/priority/exclusions. |
| TEST-017 | `RESOLVED` | `src/unit_tests/calendar.rs:108-184,203-214` covers year `0`, negative years, `i32::MIN`, large span, and `1940-02-30` / `1939-01-32` rejections. |
| TEST-018 | `RESOLVED` | Split into `tests/error_conversion.rs`, `tests/fow_event_annotation.rs`, and `tests/condition_evaluator.rs`. |
| TEST-019 | `RESOLVED` | Split into `tests/campaign_action_influence_minor.rs` and `tests/campaign_action_respond_decision.rs`. |
| TEST-020 | `RESOLVED` | Shared `make_multi_option_decision_event` and `make_decision_event` extracted to `tests/common/mod.rs:92-137` and reused across all 5 callers. |
| TEST-021 | `RESOLVED` | `tests/common/sandbox_fixture.rs` parameterizes `add_major_power` (`1029-1098`) and `add_aligned_minor` (`1101-1127`) and splits builder sub-helpers. |
| TEST-022 | `PARTIAL` | Split into focused tests except `tests/events_and_decisions_engine.rs:1426-1551`, which still bundles headroom exclusion and calendar overflow (Iter 2 `TEST-010`). |
| TEST-023 | `RESOLVED` | `tests/capitulation_engine.rs` splits cascade (`209-295`) from FoW refresh (`301-378`) and extracts `reassign_power_hexes_except` (`25-50`). |
| TEST-024 | `RESOLVED` | `tests/fow_event_annotation.rs` has 4 concise single-behavior tests (`20-60`, `65-107`, `112-165`, `170-210`). |
| TEST-025 | `RESOLVED` | `tests/campaign_action_respond_decision.rs` splits enemy masking (`185-251`) from happy-path and fallback tests (`64-131`, `320-372`). |
| TEST-026 | `RESOLVED` | `tests/error_conversion.rs:59-67` asserts `PHASE_*`/ruleset constants; `tests/fow_event_annotation.rs:170-210` asserts non-empty `VictoryTriggered`; dead `_direct_validator` removed and trait exercised at `tests/campaign_action_validator.rs:24-139`. |
| TEST-027 | `RESOLVED` | Hardcoded `"dyn_u_1"`/`"dyn_u_2"` replaced with `ground_unit_at_coord(...)` and `allocate_unit_id()` lookups. |
| TEST-028 | `RESOLVED` | `BuildPlan` explicitly includes `cargo clippy -j 8 --target wasm32-unknown-unknown -p campaign_and_events --lib -- -D warnings`. |
| TEST-029 | `RESOLVED` | `tests/common/mod.rs` uses `LandUnitSpawnParameters` / `parameters` and drops unused `power_roles`. |
| TEST-030 | `RESOLVED` | Split into `tests/campaign_action_validator.rs` with table-driven guard (`24-139`) and precedence (`145-225`) tests. |
| TEST-031 | `RESOLVED` | `src/unit_tests/{mod,command_node_resolution,static_effects}.rs` are split into concise sub-helpers. |
| TEST-032 | `RESOLVED` | `tests/wasm_parity.rs:299-305` delegates to focused per-phase helpers (`160-295`). |

### Pre-Existing (Untouched, Non-Blocking)

None — all 17 target test files have `CutFileOrigin: "new_in_cut"`.
