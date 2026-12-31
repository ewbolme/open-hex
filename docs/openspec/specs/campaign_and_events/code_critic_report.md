---
sdd_report_id: CCR-campaign_and_events
sdd_subsystem_id: campaign_and_events
sdd_status: OK
review_dispatch: "rolling; peak 4/4; eligible 5; none"
sdd_code_verdict: CHANGES_REQUESTED
active_agents: ["sdd_egm_code_auditor_authenticity", "sdd_egm_code_auditor_runtime_resilience", "sdd_egm_code_auditor_general", "sdd_egm_code_auditor_security", "sdd_egm_code_auditor_contract_readability"]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files: ["Cargo.toml", "crates/campaign_and_events/Cargo.toml", "crates/campaign_and_events/src/actions.rs", "crates/campaign_and_events/src/calendar.rs", "crates/campaign_and_events/src/capitulation.rs", "crates/campaign_and_events/src/conditions.rs", "crates/campaign_and_events/src/diplomacy.rs", "crates/campaign_and_events/src/error.rs", "crates/campaign_and_events/src/events.rs", "crates/campaign_and_events/src/headroom.rs", "crates/campaign_and_events/src/hex_search.rs", "crates/campaign_and_events/src/hex_transfer.rs", "crates/campaign_and_events/src/lib.rs", "crates/campaign_and_events/src/spawning.rs", "crates/campaign_and_events/src/types.rs", "crates/campaign_and_events/src/validation.rs", "crates/campaign_and_events/src/victory.rs"]
iteration: 1
---

# Code Critic Report: `campaign_and_events` (Iteration 1)

## 1. Executive Summary

* **Verdict**: `CHANGES_REQUESTED` (`sdd_status: OK`)
* **Active Findings**: **1** `🔴 Blocker`, **11** `🟡 Major`, **5** `🟢 Nit` (**17** deduplicated active findings from 20 raw child findings; plus **1** pre-existing non-blocking brownfield observation excluded from counts and verdict).
* **ReviewDispatch**: `rolling; peak 4/4; eligible 5; none`
* **Pruned Lenses (Pre-Dispatch)**:
  * `sdd_egm_code_auditor_agentic_security`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` §4.3.2 declares `Eval Scope: None` and zero prompt/skill/agent blueprint files are in scope).
  * `sdd_egm_code_auditor_prompt_governance`: `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (`design.md` §4.3.2 declares `Eval Scope: None` and zero prompt/skill/agent blueprint files are in scope).
* **Compaction & Full-Read Rollup**:
  * `CompactedAgents`: `[]`
  * `UnknownCompactionAgents`: `[]`
  * `CleanFullAuditedFiles`: 17/17 target production files audited in `full` mode with explicit `compacted: false` across all 5 dispatched critics (all listed in frontmatter).

### Key Takeaways

1. **Blocking Algorithmic DoS (`CODE-001`)**: `hex_search.rs` unconditionally steps all `6 * radius` virtual ring coordinates up to `max_ring_radius`, discarding out-of-bounds points inside the loop. Valid sparse `.openhex` packs within `MAX_HEX_COUNT` (e.g., `1 x 65_535` or `65_535 x 16`) can trigger over `12.88 billion` iterations per entity search, bypassing `RSK-052` DoS containment on native and `wasm32` targets.
2. **Correctness & Resilience Gaps (`CODE-002`–`CODE-004`)**: Ground-unit evacuation misclassifies capitulated nations as unaligned neutrals and relocates them onto capitulated territory; `execute_influence_minor_action` deducts `available_ic` before fallible alignment/mobilization calls; and `evaluate_capitulations` rescans `world.hexes()` once per capitulating nation (`O(|batch| * H)` amplification).
3. **Test Coverage & `AGENTS.md` Readability (`CODE-005`–`CODE-012`)**: All 15 production modules implement genuine panic-free deterministic domain logic with zero mocks or stubs (`authenticity` reported zero Blockers), but several documented `EventEffect`/capitulation/`FieldHq` branches lack tests and six `AGENTS.md` layout, helper-reuse, and doc-comment items require cleanup.
4. **Pre-Existing Workspace Dependency (`Cargo.toml:13`)**: Root workspace `serde_json = "1.0.154"` is flagged as a non-blocking `[PRE-EXISTING]` brownfield observation (unused by `campaign_and_events`).

---

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| `CODE-001` | 🔴 Blocker | `security / runtime_resilience` | `crates/campaign_and_events/src/hex_search.rs:51-156` | Unclipped ring search enables quadratic CPU DoS on skewed maps |
| `CODE-002` | 🟡 Major | `general` | `crates/campaign_and_events/src/hex_transfer.rs:333-380` | Ground evacuation treats capitulated nations as unaligned neutrals |
| `CODE-003` | 🟡 Major | `runtime_resilience / contract_readability` | `crates/campaign_and_events/src/actions.rs:156-269` | `execute_influence_minor_action` deducts IC early and spans 112 lines |
| `CODE-004` | 🟡 Major | `security / runtime_resilience` | `crates/campaign_and_events/src/capitulation.rs:64-82, 469-498` | Batch capitulation rescans full map once per capitulating nation |
| `CODE-005` | 🟡 Major | `authenticity` | `crates/campaign_and_events/src/events.rs:371-394`, `headroom.rs:173-177` | Untested `EventEffect::DeclareWar` neutral-minor, no-op, and headroom branches |
| `CODE-006` | 🟡 Major | `authenticity` | `crates/campaign_and_events/src/events.rs:410-453, 473-478, 505-516`, `hex_transfer.rs:173-180` | Untested runtime graceful no-op branches across `EventEffect` handlers |
| `CODE-007` | 🟡 Major | `authenticity` | `crates/campaign_and_events/src/capitulation.rs:328-339`, `hex_transfer.rs:492-506` | Untested neutral-minor Rule (iv) and `FieldHq` occupied-hex exclusion |
| `CODE-008` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/headroom.rs:1-331` | `headroom.rs` bundles three distinct responsibilities in one file |
| `CODE-009` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/conditions.rs:244-258` | `nation_status_required` duplicates `diplomacy::nation_status_or_error` |
| `CODE-010` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/capitulation.rs:109-245` | `build_capitulation_batch` spans 137 lines with duplicated entry logic |
| `CODE-011` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/validation.rs:80-177` | `validate_declare_war` spans 98 lines, exceeding one-screen length |
| `CODE-012` | 🟡 Major | `contract_readability` | `crates/campaign_and_events/src/victory.rs:10-22` | `evaluate_victory` doc comment omits `is_end_of_round` contract |
| `CODE-013` | 🟢 Nit | `authenticity` | `crates/campaign_and_events/src/hex_transfer.rs:124-138`, `events.rs:306-308` | Unasserted `HexCaptured` facility flags and `SetDecisionFlag` clearing |
| `CODE-014` | 🟢 Nit | `contract_readability` | `crates/campaign_and_events/src/events.rs:334-349, 610-617`, `diplomacy.rs:321-331`, `hex_transfer.rs:176-188`, `conditions.rs:202-235`, `spawning.rs:199-203` | Repeated minor-escalation and active-nation predicates across modules |
| `CODE-015` | 🟢 Nit | `contract_readability` | `crates/campaign_and_events/src/actions.rs:27-39`, `events.rs:106-117` | Public action and timeout docs omit return details |
| `CODE-016` | 🟢 Nit | `contract_readability` | `crates/campaign_and_events/src/capitulation.rs:328, 342`, `headroom.rs:230-231` | Comment abbreviations and unnecessary `pub(crate)` on `widen_usize_to_u128` |
| `CODE-017` | 🟢 Nit | `contract_readability` | `crates/campaign_and_events/src/spawning.rs:48-131`, `conditions.rs:28-110` | Borderline long functions `spawn_mobilized_or_event_unit` and `validate_condition_tree` |

### [🔴 Blocker] CODE-001: Unclipped Virtual-Coordinate Ring Search Enables Quadratic CPU DoS on Skewed Maps
* **Location**: `crates/campaign_and_events/src/hex_search.rs:51-156` (`visit_ring`, `find_nearest_ring_hex`, `find_nearest_prioritized_ring_hex`)
* **Contributing Lenses**: `security / runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  let limit = max_ring_radius(origin, scenario.map_width(), scenario.map_height());
  for radius in 1..=limit {
      let mut best_in_ring: Option<HexId> = None;
      visit_ring(scenario, origin, radius, &mut |hex_id| {
          if predicate(hex_id)? && best_in_ring.is_none_or(|current| hex_id < current) {
              best_in_ring = Some(hex_id);
          }
          Ok(())
      })?;
  ```
* **What's Wrong**:
  1. `visit_ring` iterates all `6 * radius` virtual cube-ring coordinates unconditionally for every `radius` in `1..=max_ring_radius`, discarding out-of-bounds coordinates inside the loop (`if let Some(coordinate) = axial_to_in_bounds_coord(current_q, current_r, map_width, map_height)`).
  2. `scenario_schema` accepts untrusted `.openhex` scenario packs (`RSK-052`) with `width >= 1`, `height >= 1`, and `u32::from(width) * u32::from(height) <= MAX_HEX_COUNT (1_048_576)` with no aspect-ratio cap. A small (`< 10 KB`) valid pack with `width = 1, height = 65_535`, `width = 65_535, height = 1`, or `65_535 x 16` yields `limit = 65_534` from `(0, 0)`, executing `3 * 65_534 * 65_535 = 12,884,508,690` (~12.88 billion) iterations for a single failed search (or `3 * 1535 * 1536 = 7,073,280` iterations on a square `1024 x 1024` map, ~6.75x the total map size).
  3. This helper is called per entity from `spawning.rs::resolve_spawn_hex`, `hex_transfer.rs::evacuate_ground_unit`, `hex_transfer.rs::evacuate_or_remove_field_hq`, and `capitulation.rs::evaluate_capitulations`. Moreover, `find_nearest_prioritized_ring_hex` always scans all the way to `limit` whenever no unoccupied-`FieldHq` friendly hex exists—even when a legal occupied-`FieldHq` candidate was found at `radius == 1`. Repeating `SpawnUnit` or displacing dozens of units amplifies this to `10^11`–`10^12` iterations, hanging native hosts and freezing single-threaded `wasm32` runtimes.
* **How to Fix**:
  1. Analytically clip each of the six monotonic ring edges in `visit_ring` to `[0, map_width) x [0, map_height)` in `O(1)` integer arithmetic before stepping so only in-bounds coordinates are visited (bounding total visited coordinates across all rings strictly by `<= map_width * map_height <= MAX_HEX_COUNT`).
  2. Alternatively (or additionally), fall back to a single `O(W * H)` row-major or pre-partitioned friendly-land-hex scan tracking the exact same `(hex_distance, hex_id)` (or `(has_field_hq, hex_distance, hex_id)`) minimum once `radius > map_width.min(map_height)` or cumulative ring steps exceed `map_width * map_height`, preserving bit-identical `CINV-1` selection order.
* **Tests to Add**: Unit tests on skewed valid maps (e.g., `1 x 4096`, `4096 x 1`, `65_535 x 1` or bounded equivalent) verifying exact `CINV-1` parity with linear `(distance, hex_id)` / `(has_field_hq, distance, hex_id)` selection and confirming step counts stay strictly bounded by `O(W * H)` when no candidate (or only an occupied-`FieldHq` candidate) exists.

### [🟡 Major] CODE-002: Ground-Unit Evacuation Treats Capitulated Nations as Unaligned Neutrals
* **Location**: `crates/campaign_and_events/src/hex_transfer.rs:333-380` (`evacuate_ground_unit`, `is_ground_evacuation_hex_legal`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
            can_share_friendly_access(world.diplomacy_weather(), controller, &hex_owner)
                .map_err(map_sim_error)
        }
        None => Ok(&hex_owner == unit_owner),
    }
  ```
* **What's Wrong**:
  1. Starting from a valid `WorldState` passing `world.verify_cinv6() == Ok(())` (e.g., restored via `WorldState::from_checkpoint` or after a direct `world.capitulate_nation(&NationId::Major { id: B })`) where a capitulated major power `B` (or a capitulated/capitulated-controller aligned minor `M`) still owns an unoccupied land hex `H1` and has a ground unit `u` on `H0` (owned by `B` or `C`), executing `EventEffect::TransferHexes { hexes: [H0], new_owner: A }` (via `evaluate_campaign_events`, `RespondDecision`, or `resolve_expired_pending_decisions`) or `evaluate_capitulations` on `C` (with `B` previously capitulated and thus absent from `batch_nation_set`) displaces `u` into `displaced.ground_units`.
  2. In Sub-pass B, `evacuate_ground_unit` calls `resolve_active_controller(world, &owner_nation)` (line 333), which returns `None` for capitulated major powers, capitulated aligned minors, and aligned minors with a capitulated controller—indistinguishable from unaligned neutral minors.
  3. `is_ground_evacuation_hex_legal` then takes `None => Ok(&hex_owner == unit_owner)` (line 378), bypassing `sim_core::can_share_friendly_access` and returning `Ok(true)` for `H1` (owned by previously capitulated `B`, which is also absent from `excluded_nations`), relocating the capitulated nation's unit onto capitulated territory via `world.move_ground_unit` instead of destroying it via `world.destroy_ground_unit` as required by `design.md` §2.3.1, §2.3.3 #5 Sub-pass B, and §2.3.4 Phase 2b-ii.
* **How to Fix**:
  1. In `evacuate_ground_unit`, inspect the unit owner's diplomatic status directly: if `!status.spawned || status.capitulated`, skip ring search and destroy the unit immediately via `world.destroy_ground_unit`.
  2. Otherwise distinguish controlled nations from unaligned neutrals using `world.controlling_major_power(&owner_nation)?` (not `resolve_active_controller`): when `Some(controller)`, evaluate `can_share_friendly_access(world.diplomacy_weather(), &controller, &hex_owner)?` (rejecting capitulated controllers and previously capitulated `hex_owner`s); when `None` (strictly an active unaligned neutral minor), also verify the candidate `hex_owner` is spawned and `!capitulated` before allowing `&hex_owner == unit_owner`.
* **Tests to Add**: Regression tests covering `TransferHexes` and `evaluate_capitulations` displacing a ground unit owned by a previously capitulated major power (or an aligned minor whose controller is already capitulated) while an unoccupied land hex of that nation still exists, asserting the unit is destroyed rather than relocated onto capitulated territory.

### [🟡 Major] CODE-003: `execute_influence_minor_action` Deducts `available_ic` Early and Exceeds One-Screen Length
* **Location**: `crates/campaign_and_events/src/actions.rs:156-269` (`execute_influence_minor_action`)
* **Contributing Lenses**: `runtime_resilience / contract_readability`
* **Verbatim Evidence**:
  ```rust
    updated_economy.available_ic -= spend_amount;
    world
        .set_power_economy(active_power, updated_economy)
        .map_err(map_sim_error)?;

    let mut events = Vec::new();
    if reaches_join_threshold {
        align_or_spawn_minor_with_events(
            world,
            minor_nation_id,
            active_power,
            false,
            true,
            &mut events,
        )?;
    } else {
        world
            .set_minor_alignment(minor_nation_id, updated_alignment)
            .map_err(map_sim_error)?;
    }
  ```
* **What's Wrong**:
  1. **Non-atomic IC deduction (`runtime_resilience`)**: `execute_campaign_action` promises zero `WorldState` mutation on error (`CINV-4`), yet `execute_influence_minor_action` commits `world.set_power_economy` before executing `align_or_spawn_minor_with_events` (which mutates diplomacy state and calls `spawn_mobilization_roster`) or `world.set_minor_alignment`. Unlike `validate_static_effects`, Phase 1 does not validate `minor_mobilization_forces` unit types against `scenario.unit_types()`, so any `Err` from `align_or_spawn_minor_with_events` or `set_minor_alignment` leaves `available_ic` permanently deducted without rollback.
  2. **Function length (`contract_readability`)**: Breaches `AGENTS.md` Layout ("Keep functions short enough to read on one screen, and split the ones that are not."). The function spans 112 lines, interleaving minor-target validation, IC-spend and economy-stockpile lookup, active-side resolution, alignment calculation, threshold headroom checking, and state mutation in one body.
* **How to Fix**:
  1. Execute `align_or_spawn_minor_with_events` or `set_minor_alignment` before `set_power_economy` (neither reads `world.economy()`), and validate `minor_mobilization_forces` unit types in Phase 1 before mutating `WorldState`.
  2. Extract the read-only Phase-1 precondition checks and alignment computation into a dedicated helper returning a small validated plan struct so `execute_influence_minor_action` only orchestrates validation and commits mutations on one screen.
* **Tests to Add**: Add a unit test verifying `available_ic` remains unchanged if Phase-1 validation rejects a threshold-reaching `InfluenceMinor` action (including missing/invalid mobilization unit type if constructible via internal helpers).

### [🟡 Major] CODE-004: Batch Capitulation Rescans Full `world.hexes()` Once Per Capitulating Nation
* **Location**: `crates/campaign_and_events/src/capitulation.rs:64-82, 469-498` (`evaluate_capitulations`, `collect_owned_land_hexes`)
* **Contributing Lenses**: `security / runtime_resilience`
* **Verbatim Evidence**:
  ```rust
    // Phase 2b-i: Batch-wide Sub-pass A hex transfers across every nation with a conqueror power.
    for entry in &batch {
        if let Some(conqueror_power) = &entry.conqueror_power {
            let owned_hexes = collect_owned_land_hexes(world, &entry.nation)?;
  ```
* **What's Wrong**:
  1. In Phase 2b-i of `evaluate_capitulations`, `collect_owned_land_hexes` performs a full linear scan over `world.hexes()` (up to `MAX_HEX_COUNT = 1_048_576`) for every capitulating nation in `batch` that has a `conqueror_power`.
  2. While `scenario_schema` caps `major_powers` at `MAX_MAJOR_POWERS = 32`, `minor_nations` has no explicit count cap beyond the 64 MiB single-file limit and `MAX_HEX_COUNT`. A crafted valid `.openhex` pack with thousands of aligned minor nations under one major power on a max-size map causes a single controlling-major cascade to perform `O(|batch| * H)` iterations (e.g., 5,000 aligned minors on a 1,048,576-hex map executes `> 5.24 billion` iterations in one pass).
* **How to Fix**: Replace the per-entry `collect_owned_land_hexes` loop with a single `O(H)` pre-pass over `world.hexes()` that buckets owned land `HexId`s (preserving ascending `HexId` order) into a `BTreeMap<NationId, Vec<HexId>>` for all `batch` nations having `conqueror_power.is_some()`, then iterate `batch` in canonical `[Minor ASC, Major ASC]` order using those pre-bucketed slices.
* **Tests to Add**: Add a multi-nation capitulation test confirming identical transfer/event order using the pre-bucketed `O(H)` scan across a major power and multiple cascading aligned minors.

### [🟡 Major] CODE-005: Untested `EventEffect::DeclareWar` Neutral-Minor, Inactive/Same-Side No-Op, and Minor Headroom Branches
* **Location**: `crates/campaign_and_events/src/events.rs:371-394` (`apply_declare_war_effect`), `crates/campaign_and_events/src/headroom.rs:173-177` (`count_effect_slice_max_spawns`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let target_status = nation_status_or_error(world, target)?;
  if !is_nation_controller_active(world, &target_status)
      || target_status.side_id == aggressor_status.side_id
  {
      return Ok(());
  }
  ```
  ```rust
  let Some(aggressor_side) = resolve_playable_side(scenario, &aggressor_status.side_id) else {
      return Ok(());
  };
  let Some(opposing_controller) = select_opposing_controller(world, aggressor_side) else {
      return Ok(());
  };
  execute_declare_war_transition(world, aggressor, target, Some(&opposing_controller), events)
  ```
  ```rust
  EventEffect::DeclareWar { target, .. } => match target {
      NationId::Minor { id } => count_minor_mobilization_spawns(scenario, id)?,
      NationId::Major { .. } => 0,
  },
  ```
* **What's Wrong**:
  1. Across all 17 files in `TargetTestFiles`, `EventEffect::DeclareWar` is executed only against `major_nation("germany")`, leaving four production branches unexercised:
  2. Neutral-minor war declaration via `EventEffect::DeclareWar { target: NationId::Minor { .. } }` (`events.rs:388-394`) aligning the neutral minor under the chosen opposing major power and mobilizing its dormant roster.
  3. Counting `minor_mobilization_forces` for `EventEffect::DeclareWar { target: NationId::Minor { .. } }` in the pre-commit `next_entity_seq` headroom check (`headroom.rs:174-175`).
  4. The graceful no-op when `select_opposing_controller` returns `None` (`events.rs:391-393`).
  5. The graceful no-op at `events.rs:372-376` when `target` is inactive (capitulated/unspawned/capitulated controller) or moved onto `aggressor`'s own side at runtime.
* **How to Fix**: Add focused integration test cases in `crates/campaign_and_events/tests/events_and_decisions_engine.rs` covering each of those four branches.
* **Tests to Add**: `EventEffect::DeclareWar` targeting an unaligned neutral minor with dormant mobilization forces (alignment, event ordering, mobilization, and near-`u64::MAX` `IntegerOverflow` pre-mutation headroom check), plus runtime no-op tests for an inactive target, a neutral minor already aligned to `aggressor`'s side, and zero surviving opposing major powers.

### [🟡 Major] CODE-006: Untested Runtime Graceful No-Op Branches Across `EventEffect` Handlers
* **Location**: `crates/campaign_and_events/src/events.rs:410-453, 473-478, 505-516` (`apply_align_minor_effect`, `apply_spawn_minor_effect`, `apply_spawn_unit_effect`, `apply_adjust_gauge_effect`), `crates/campaign_and_events/src/hex_transfer.rs:173-180` (`is_transfer_recipient_active`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let minor_eligible = world
      .diplomacy_weather()
      .minor_nations
      .get(minor_nation)
      .is_some_and(|minor| {
          minor.spawned && !minor.capitulated && minor.controlling_major_power.is_none()
      });
  if is_spawnable || !minor_eligible || !is_major_power_active(world, controlling_major_power) {
      return Ok(());
  }
  ```
  ```rust
  let minor_eligible = world
      .diplomacy_weather()
      .minor_nations
      .get(minor_nation)
      .is_some_and(|minor| !minor.spawned && !minor.capitulated);
  if !is_spawnable || !minor_eligible || !is_major_power_active(world, controlling_major_power) {
      return Ok(());
  }
  ```
* **What's Wrong**:
  1. `AlignMinor` with an active controller when `minor_nation` is already aligned or capitulated (`events.rs:410-418`, `!minor_eligible`) is untested (existing test only fails `!is_major_power_active` with capitulated `france`).
  2. `SpawnMinorNation` with an active controller when `minor_nation` is already spawned or capitulated (`events.rs:445-452`, `!minor_eligible`) is untested (existing test only fails `!is_major_power_active` with capitulated `france`).
  3. `SpawnUnit` when `owner_nation` is an unaligned spawned minor (e.g., `norway` prior to alignment) or a capitulated major power (`france`) (`events.rs:474-476` via `resolve_active_controller`) is untested.
  4. `AdjustMorale` and `AdjustMobilization` targeting a capitulated major power (`events.rs:505-516`) are untested (existing test only checks minor nations `czech` and `belgium`).
  5. `TransferHexes` targeting a capitulated major power (`hex_transfer.rs:175-179`) is untested (existing test only checks minor recipients `poland` and `belgium`).
* **How to Fix**: Extend `crates/campaign_and_events/tests/events_and_decisions_engine.rs` to execute each of these reachable runtime no-op states with an active controlling power.
* **Tests to Add**: Already-aligned/capitulated `AlignMinor`, already-spawned/capitulated `SpawnMinorNation`, unaligned-minor and capitulated-major `SpawnUnit`, capitulated-major `AdjustMorale`/`AdjustMobilization`, and capitulated-major `TransferHexes`, asserting zero events and zero unintended state mutations.

### [🟡 Major] CODE-007: Untested Capitulation Neutral-Minor Rule (iv) Fallthrough and Non-Friendly Ground-Unit `FieldHq` Evacuation Exclusion
* **Location**: `crates/campaign_and_events/src/capitulation.rs:328-339` (`select_conqueror_power`), `crates/campaign_and_events/src/hex_transfer.rs:492-506` (`classify_field_hq_destination`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  // (iii) Lowest surviving allied major on C's own side (neutral minors match no major power).
  if let Some(allied_major) = surviving_majors.iter().find(|major_id| {
      diplomacy
          .major_powers
          .get(*major_id)
          .is_some_and(|power| &power.side_id == nation_side_id)
  }) {
      return Ok(Some(allied_major.clone()));
  }

  // (iv) No eligible surviving major exists (skip territory transfer).
  Ok(None)
  ```
  ```rust
  if let Some(occupant_unit_id) = world.ground_unit_at(candidate_hex)
      && let Some(occupant_unit) = world.entities().ground_units.get(occupant_unit_id)
  {
      if excluded_nations.contains(&occupant_unit.owner_nation) {
          return Ok(None);
      }
      if !can_share_friendly_access(
          world.diplomacy_weather(),
          hq_power,
          &occupant_unit.owner_nation,
      )
      .map_err(map_sim_error)?
      {
          return Ok(None);
      }
  }
  ```
* **What's Wrong**:
  1. In `capitulation.rs:328-339`, `design.md` §2.3.4 Rule (iv) explicitly covers an unaligned neutral minor whose `victor_side` has zero surviving major powers while surviving major powers still exist on the opposite side. The current Rule (iv) test (`evaluate_capitulations_skips_hex_transfers_on_double_extinction`) empties `surviving_majors` completely, leaving Rule (iii)'s non-matching-side fallthrough (`&power.side_id == nation_side_id` returning `false` across non-empty `surviving_majors`) untested.
  2. In `hex_transfer.rs:492-506`, `design.md` §2.3.3 #5 requires `FieldHq` evacuation to reject candidate friendly land hexes occupied by non-friendly ground units. Neither `events_and_decisions_engine.rs` nor `capitulation_engine.rs` places a non-friendly ground unit on an otherwise-eligible friendly land hex to confirm `classify_field_hq_destination` skips it.
* **How to Fix**: Add the two missing integration tests covering Rule (iii)->(iv) fallthrough with non-empty `surviving_majors` and `FieldHq` evacuation skipping occupied non-friendly hexes.
* **Tests to Add**: In `capitulation_engine.rs`, collapse an unaligned neutral (`norway`, capital occupied by `germany`) in the same batch as `germany` while `uk`/`usa` survive and assert `norway`'s hexes are not transferred to `uk`/`usa` and `verify_cinv6()` holds. In `events_and_decisions_engine.rs`, place a non-friendly ground unit on the closest friendly land hex and verify `FieldHq` evacuation skips it (or reparents/removes if no other legal hex exists).

### [🟡 Major] CODE-008: `headroom.rs` Bundles Three Distinct Responsibilities in One File
* **Location**: `crates/campaign_and_events/src/headroom.rs:1-331`
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  //! Phase-1 static `EventEffect` validation, `SpawnUnit` command-node fallback resolution, and
  //! conservative `O(1)` `next_entity_seq` headroom checking (`G-2`, `G-4`, `INV-3`, `REV-026`).
  ```
* **What's Wrong**: Breaches `AGENTS.md` Layout ("One job per file. When a file starts doing a second job, split it."). The file combines (1) static `EventEffect` validation (`validate_static_effects`, `validate_single_static_effect`, `validate_static_*`), (2) runtime `SpawnUnit` command-node fallback resolution (`resolve_spawn_command_node`, `is_operational_node_for_power`), and (3) `next_entity_seq` headroom accounting (`count_minor_mobilization_spawns`, `count_effect_slice_max_spawns`, `ensure_next_entity_seq_headroom`, `count_live_entities`, `widen_usize_to_u128`, `checked_add_u128`).
* **How to Fix**: Split static effect validation into its own module (e.g., `effect_validation.rs`) and move `resolve_spawn_command_node` + `is_operational_node_for_power` into `spawning.rs` or `diplomacy.rs` (beside `select_minor_target_command_node`), leaving `headroom.rs` strictly for `next_entity_seq` headroom checks.

### [🟡 Major] CODE-009: Duplicate Helper `nation_status_required` Copies `diplomacy::nation_status_or_error`
* **Location**: `crates/campaign_and_events/src/conditions.rs:244-258` (`nation_status_required`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Looks up runtime diplomatic status for a pre-validated nation identifier.
  fn nation_status_required(
      world: &WorldState,
      nation: &NationId,
  ) -> Result<sim_core::NationDiplomaticStatus, CampaignError> {
  ```
* **What's Wrong**: Breaches `AGENTS.md` Layout ("Code used by more than one module lives in a shared module. Never copy a helper."). `diplomacy::nation_status_or_error` (`crates/campaign_and_events/src/diplomacy.rs:32-45`) already performs the exact same lookup and `CampaignErrorCode::PreconditionFailed` mapping with only minor wording difference in the static error string.
* **How to Fix**: Remove `nation_status_required` from `conditions.rs` and reuse `crate::diplomacy::nation_status_or_error` at both call sites (`evaluate_validated_condition` and `evaluate_hex_controlled_by`).

### [🟡 Major] CODE-010: `build_capitulation_batch` Exceeds One-Screen Length and Repeats Entry Construction
* **Location**: `crates/campaign_and_events/src/capitulation.rs:109-245` (`build_capitulation_batch`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// cascades, resolves conqueror powers strictly from surviving majors, and orders `[Minor, Major]`.
  fn build_capitulation_batch(
      world: &WorldState,
  ) -> Result<Vec<CapitulationBatchEntry>, CampaignError> {
  ```
* **What's Wrong**: Breaches `AGENTS.md` Layout ("Keep functions short enough to read on one screen, and split the ones that are not." and "Do not repeat a block of logic. Factor it into one function."). `build_capitulation_batch` spans 137 lines, and lines 177–242 duplicate capital-coordinate lookup, `side_id` lookup, `select_conqueror_power`, and `CapitulationBatchEntry` push across `eligible_minors` and `eligible_majors` (with lines 115–155 similarly repeating the eligibility scan).
* **How to Fix**: Factor a shared `build_batch_entry` helper (taking `(NationId, HexCoord, SideId, PlayableSide)` or equivalent) and separate eligibility collection from batch-entry construction so each function fits comfortably on one screen.

### [🟡 Major] CODE-011: `validate_declare_war` Exceeds One-Screen Length
* **Location**: `crates/campaign_and_events/src/validation.rs:80-177` (`validate_declare_war`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Validates `CampaignAction::DeclareWar` strictly against `ValidationView` and `StaticScenario`.
  fn validate_declare_war(
      view: &ValidationView<'_>,
      scenario: &StaticScenario,
      active_power: &MajorPowerPublicView,
      target: &NationId,
  ) -> Result<(), ValidationError> {
  ```
* **What's Wrong**: Breaches `AGENTS.md` Layout ("Keep functions short enough to read on one screen, and split the ones that are not."). The function spans 98 lines because both `NationId::Major` and `NationId::Minor` (aligned and unaligned neutral) validation branches are inlined directly inside the `match`.
* **How to Fix**: Split the two arms into focused helpers (`validate_declare_war_major` and `validate_declare_war_minor`) so each validation path fits easily on one screen.

### [🟡 Major] CODE-012: `evaluate_victory` Doc Comment Omits `is_end_of_round` Input Contract
* **Location**: `crates/campaign_and_events/src/victory.rs:10-22` (`evaluate_victory`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// Evaluates permanent campaign victory by total opposing major-power capitulation or end-of-round
  /// `max_rounds` victory-point tiebreak (`PHASE_VICTORY_CHECK`).
  ///
  /// Idempotent once `world.turn_meta().victor` is already declared, returning `VictoryOutcome` with
  /// current active VP totals and an empty `events` vector without mutating `WorldState`.
  ```
* **What's Wrong**: Breaches `AGENTS.md` Doc comments ("For a public class or function, the doc comment says what it does and what a caller must know: inputs, result, and errors raised."). The doc comment never names or explains `is_end_of_round` (that `max_rounds` VP tiebreaking only fires when `is_end_of_round` is `true`, and exact ties/double-extinction award `PlayableSide::Allies`) or what `VictoryOutcome` contains on a newly triggered victory.
* **How to Fix**: Update `evaluate_victory`'s doc comment to document `is_end_of_round`, the Allies tiebreak rule (for both exact VP ties and double-extinction), and the returned `VictoryOutcome` fields.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| `CODE-013` | `crates/campaign_and_events/src/hex_transfer.rs:124-138`, `events.rs:306-308` | Tests assert `HexCaptured` only with `false` facility flags or `..`, and only test `SetDecisionFlag { value: true }`. | Assert `has_port: true` / `has_airfield: true` on captured facility hexes (e.g., `(1, 4)`, `(0, 0)`) and verify `SetDecisionFlag { value: false }` clears flags from `decision_flags`. |
| `CODE-014` | `crates/campaign_and_events/src/events.rs:334-349, 610-617`, `diplomacy.rs:321-331`, `hex_transfer.rs:176-188`, `conditions.rs:202-235`, `spawning.rs:199-203` | Minor-belligerency escalation, active-nation checks, `resolve_playable_side`, and `resolve_hex_owner` lookups are duplicated across modules. | Reuse `diplomacy::resolve_playable_side` and `hex_transfer::resolve_hex_owner`, and centralize shared `is_major_power_active` and minor-escalation helpers in `diplomacy.rs`. |
| `CODE-015` | `crates/campaign_and_events/src/actions.rs:27-39`, `events.rs:106-117` | `resolve_expired_pending_decisions` omits that `triggered_events`/`registered_decisions` are always empty; `execute_campaign_action` omits `ic_spent == 0` outside `InfluenceMinor`. | Add one concise sentence to each public doc comment stating those return-value guarantees. |
| `CODE-016` | `crates/campaign_and_events/src/capitulation.rs:328, 342`, `headroom.rs:230-231` | Comments use shorthand `TF` and single-letter `C`; `widen_usize_to_u128` is unnecessarily `pub(crate)`. | Spell out `task-force` and `capitulating nation` in comments and narrow `widen_usize_to_u128` to private `fn`. |
| `CODE-017` | `crates/campaign_and_events/src/spawning.rs:48-131`, `conditions.rs:28-110` | `spawn_mobilized_or_event_unit` (~84 lines) and `validate_condition_tree` (~83 lines) are borderline over one screen. | Optionally extract per-domain spawn builders if `spawning.rs` grows further; otherwise acceptable as-is. |

### Pre-Existing (Untouched, Non-Blocking)

* **`Cargo.toml:13` (`[workspace.dependencies].serde_json = "1.0.154"`)** — *Lens: `security` | `CutFileOrigin: "brownfield"` | Excluded from active counts and verdict*:
  * Root `Cargo.toml` was only edited in Cut 9 to register `crates/campaign_and_events` in `members` and `default-members`, and `crates/campaign_and_events/Cargo.toml` does not directly depend on or call `serde_json`.
  * Version `1.0.154` (resolved at `1.0.154` in `Cargo.lock`) is affected by `RUSTSEC-2026-0650` (`>= 1.0.29, < 1.0.157`, stack-overflow DoS via `$serde_json::private::RawValue`), `RUSTSEC-2026-0649` (`>= 1.0.105, < 1.0.157`, skipped JSON validation on `RawValue` from `Map`), and `RUSTSEC-2026-0659` (`>= 1.0.105, < 1.0.156`, non-UTF-8 error / UB on `bool` map keys). None of the vulnerable paths are used by `campaign_and_events`.
  * **Suggested Follow-up**: Upgrade `[workspace.dependencies].serde_json` to `>= "1.0.157"` and run `cargo update -p serde_json` in a workspace dependency maintenance pass.

---

## 3. Recommended Action Plan

1. **Fix Blocker First (`CODE-001`)**: Analytically clip `hex_search.rs::visit_ring` edges to map bounds (and/or fall back to an `O(W * H)` linear scan preserving exact `(distance, hex_id)` / `(has_field_hq, distance, hex_id)` tiebreaking) so worst-case search cost is strictly bounded by `O(W * H)` on skewed valid `.openhex` maps.
2. **Fix Correctness & Resilience Majors (`CODE-002`–`CODE-004`)**:
   * Update `hex_transfer.rs::evacuate_ground_unit` / `is_ground_evacuation_hex_legal` to destroy units owned by capitulated nations (and check `controlling_major_power` plus active `hex_owner` for unaligned neutrals).
   * Reorder `actions.rs::execute_influence_minor_action` so alignment/mobilization succeeds before `set_power_economy` and validate mobilization unit types in Phase 1 (splitting validation into a helper to satisfy `AGENTS.md`).
   * Bucket owned land hexes in a single `O(H)` pass in `capitulation.rs::evaluate_capitulations` instead of calling `collect_owned_land_hexes` per nation.
3. **Add Missing Branch Tests (`CODE-005`–`CODE-007`, `CODE-013`)**: Cover `EventEffect::DeclareWar` neutral-minor/headroom/no-op paths, remaining `EventEffect` runtime no-ops, neutral-minor capitulation Rule (iv) with non-empty `surviving_majors`, `FieldHq` evacuation skipping non-friendly occupied hexes, `HexCaptured` facility flags, and `SetDecisionFlag { value: false }`.
4. **Resolve `AGENTS.md` Readability & Layout Majors (`CODE-008`–`CODE-012`) & Nits (`CODE-014`–`CODE-017`)**: Split `headroom.rs` by responsibility, remove duplicate `conditions.rs::nation_status_required`, split `build_capitulation_batch` and `validate_declare_war`, document `evaluate_victory`'s `is_end_of_round` contract, and clean up the minor duplication/doc/comment nits.
5. **Re-Verify**: Re-run native and `wasm32-unknown-unknown` `cargo clippy` and `cargo test -p campaign_and_events`, plus `cargo run -j 8 -p xtask -- check`, before dispatching Iteration 2 re-audit.
