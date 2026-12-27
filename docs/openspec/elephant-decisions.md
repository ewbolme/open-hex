# Open-Hex Elephant Decisions Ledger

> **Authority & Isolation Notice:** Every entry below is an **Elephant decision** made under upfront user delegation—never a fresh human sign-off. Adopted requirements live in each cut's `design.md` (or `architecture_brief.md` for cross-cut alignments). Do **not** pass this ledger to blind Goldfish reviewers or code/test auditors.

---

## High-Impact / Hard-to-Reverse Choices Flagged for Review

- **Prior Settled (`34e307a`, `REV-004`):** Eliminated `Stage2StagingTx`, `WorldState::try_transact`, and dynamic CoW rollback wrappers from `sim_core` in favor of strictly forward-only precondition-checked mutators (aligned across `architecture_brief.md` in `DEC-007`).
- **`DEC-002` (`sim_core`, `REV-005`):** Locked `WorldDynamicState` checkpoint encoding to `bundle_hash` + `nation_table` + compact `Vec<Option<NationSlot>>` and pinned Turn-1 defaults (`active_side = PlayableSide::Allies`, `next_entity_seq = 1`).
- **`DEC-003` (`sim_core`, `REV-006`):** Replaced positional `active_power_index: u16` with validated `active_power: MajorPowerId` and locked `MemoryEnvelope::payload_digest` to unprefixed lowercase 64-char hex `SHA-256(payload_utf8.as_bytes())`.
- **`DEC-005` (`sim_core`, `REV-009`):** Locked `TurnAction` wire ABI (`ReinforceAirWing`, `DisembarkGroundUnit`, `FieldHq` excluded from `CommandableEntityRef` in v1) and open `SimPhaseId(u16)` cut-reserved ranges.
- **`DEC-006` (`sim_core`, `REV-011`):** Locked Cut 2 `xtask` export scope strictly to the 5-DTO transitive closure (`AssetManifest`, `TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`), deferring unreferenced `scenario_schema` codegen derives to Cut 3 (`fog_of_war`).
- **`DEC-008` (`sim_core`, `REV-017`):** Restricted `RoleTopology` strictly to coordinate-free strategic nodes (`RoleCommandNodeKind { NationalHighCommand, TheaterBranchCommand }`), eliminating `FieldHq` coordinates from global wire DTOs (`CINV-2`), moving immutable `sides` onto `Arc<StaticScenario>`, and deriving `role_topology` from persisted `command_nodes` + `power_roles`.
- **`DEC-009` (`sim_core`, `REV-019`):** Aligned `StaticScenario::effective_{ground,naval,air}_stats` and `is_hex_in_airfield_range` to take explicit `tier: u8` via `unit_type.tech_track` (so active units pass `refit_tier`), initialized Turn-1 OOB `refit_tier` from `initial_tech_tiers`, and pinned per-domain `TechTierModifiers` formulas and bounds.
- **`DEC-013` (`sim_core`, `TEST-001`):** Cut-local amendment to `sim_core/design.md` §2.4.2–§2.4.3 pinning canonical big-endian binary framing, `u8` enum discriminants, and struct field traversal order for `WorldStateHash`, `SimRngKey`, and `AiRngKey`.
- **`DEC-018` (`fog_of_war`, `RSK-071`, `RSK-081`, `RSK-100`, `RSK-134`):** Locked Cut 3 visibility derivation (`refit_tier`-adjusted sensor radii, facility/HQ/attachment radius `1`, capitulated exclusion), type-separated `Detailed*View` vs. `Spotted*View` redaction, `Serialize`-only crate-private `RenderSlice`, canonical per-chunk SHA-256 `state_revision`/`chunk_revision` tracking, dynamic anchor-radius `TheaterFowSlice` AO, `&self` read-only `validate_action` harness, and `ReplayObserverSession` pre-terminal observer handle.
- **`DEC-019` (`fog_of_war`, `REV-001`–`REV-042`):** Upgraded Cut 3 session architecture so `FowSession` owns `WorldState` with guarded mutation gates, eager per-side event/combat filtering retained across opponent turns, monotonic `TurnStart -> Stage2Strategic -> LiveExecution` stage transitions, single-method `DomainActionValidator` over unified `Stage2ValidationView`, `&self` read projections backed by lazy dynamic-only borrowed-chunk hashing (`sim_core` additive chunk borrow accessor), public `hex.owner` borders, `CombatReportLog` + `ObserverView` in 12-root-DTO `xtask` closure, and no-combat naval/air ops in `testkit::ReferenceEngine`.

---

## Decision Log

### DEC-001 — Legacy Cut 1 (`scenario_schema`) SDD-EGM v1.3.1 Metadata Adaptation
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `scenario_schema`
- **Impact:** Low (metadata/structure only; zero behavioral or schema changes)
- **Related Findings:** None (`sdd_egm_workspace_status.py` / `sdd_egm_concordance_lint.py --structure`)
- **Decision:** Add `sdd_impl_status: VERIFIED` to `docs/openspec/specs/scenario_schema/design.md` frontmatter and adapt Section 4.1 from the legacy `Target Files Delta Table` to the SDD-EGM v1.3.1 `Deliverable Status` table (`Done | Deliverable | Test Tier`) with `[x]` on all verified deliverables, after confirming 100% pass across all native, Windows NTFS junction, `wasm32`, `clippy`, `fmt`, `xtask check`, and `pnpm` checks.
- **Rationale:** Cut 1 was built before SDD-EGM v1.3.1 required `sdd_impl_status` and `Deliverable Status` columns; without adaptation, `sdd_egm_workspace_status.py` marks `scenario_schema` `[TODO]` and reports `sim_core` as blocked.
- **Main Alternative & Trade-off:** Leave legacy Section 4.1 untouched and manually override status routing. Rejected because `sdd_egm_concordance_lint.py --structure` fails with exit 1 and downstream tooling relies on `sdd_impl_status: VERIFIED`.
- **Affected Contracts / Cuts:** `docs/openspec/specs/scenario_schema/design.md`, SDD-EGM routing for Cuts 2–17.
- **How to Revisit:** Edit `docs/openspec/specs/scenario_schema/design.md` frontmatter or Section 4.1 directly; zero code impact.

### DEC-002 — `sim_core` Checkpoint Encoding, Public Contracts & Turn-1 Defaults
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** High (determines `WorldStateHash` golden vectors and `match_protocol` checkpoint wire layout)
- **Related Findings:** `sim_core` `REV-005`, `REV-012`
- **Decision:** Lock `WorldDynamicState` to `bundle_hash` + `nation_table: Vec<NationId>` + compact `Vec<Option<NationSlot>>`; reuse `scenario_schema::StaffStageDef` and `RoleBindingDef` in `RoleTopology`; retain `major_power_defs`/`minor_nation_defs` (carrying `capitulation_threshold_bps`, `spawnable_midgame`) on `StaticScenario`; pin Turn-1 defaults (`turn = 1`, `active_side = PlayableSide::Allies`, `active_power` = lexicographically first Allied `MajorPowerId`, `action_seq = 0`, `next_entity_seq = 1`, `hex.mine_developed = deposit.starts_developed`, `available_ic = 0`, `last_ic_headroom_bps = 0`, `convoy_interdiction_bps = 0` per declared route, initial ground/naval `movement_points_remaining` from base stats).
- **Rationale:** Avoids up to 1M per-hex heap `String`s in checkpoints (`wasm32` memory budget), eliminates duplicate role-topology DTOs, and pins every hashed Turn-1 field deterministically.
- **Main Alternative & Trade-off:** Serialize `Option<NationId>` per hex in checkpoints (more self-describing JSON, much heavier RAM/serialization on large maps) or start `active_side` with Axis (arbitrary; `Allies < Axis` follows `PlayableSide`'s canonical `Ord`).
- **Affected Contracts / Cuts:** `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, `turn_engine`, `match_protocol`.
- **How to Revisit:** Update `sim_core/design.md` §2.2–§2.3 and regenerate golden hash vectors before Cut 12 (`match_protocol`) locks save containers.

### DEC-003 — `sim_core` Construction Signatures, `active_power: MajorPowerId` & `MemoryEnvelope` Digest
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** High (public API & `MemoryEnvelope` wire contract)
- **Related Findings:** `sim_core` `REV-006`, `REV-012`
- **Decision:** Retain owned `WorldState::from_scenario(ScenarioBundle, u64)` while adding `StaticScenario::from_bundle(ScenarioBundle) -> Result<Arc<StaticScenario>, SimError>` + `WorldState::from_static_scenario(Arc<StaticScenario>, u64)`; replace positional `active_power_index: u16` with validated `active_power: MajorPowerId`; lock `MemoryEnvelope::payload_digest` to unprefixed lowercase 64-char hex `SHA-256(payload_utf8.as_bytes())` with validating `Deserialize`, `from_verified_json`, `verify_for_world`, and non-reflecting `from_json_str` wire helpers.
- **Rationale:** Avoids extra cloning on single-match init while enabling zero-copy `Arc<StaticScenario>` reuse in `standard_ai` batches and `match_protocol` replays; eliminates capitulation index-shift bugs; prevents fail-open `MemoryEnvelope` deserialization.
- **Main Alternative & Trade-off:** Borrow `&ScenarioBundle` in `from_scenario` (forces cloning all scenario maps/tables on every call) or domain-separate `MemoryEnvelope` digest (adds ceremony when `verify_for_world` already checks header `(side_id, major_power_id)` binding).
- **Affected Contracts / Cuts:** `sim_core`, `agent_prompts_and_memory`, `llm_orchestrator`, `match_protocol`, `standard_ai`.
- **How to Revisit:** Adjust signatures before Cut 3/12/13 depend on them; digest format changes bump `MEMORY_SCHEMA_VERSION`.

### DEC-004 — `sim_core` `CINV-6` Mutator Edge Cases & Ship Custody
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** Medium (affects Cut 9 alignment/capitulation and Cut 10 naval/amphibious ops)
- **Related Findings:** `sim_core` `REV-008`
- **Decision:** Store per-ship `owner_nation: NationId` on `ShipRecord` and enforce same controlling `MajorPower` custody in `assemble_task_force`; apply deterministic ASCII-prefix truncation (`64 - prefix.len() - suffix.len()`) for dynamic minor theater/role slugs; couple `set_nation_belligerent_true` atomically from `MajorPower` to aligned non-capitulated minors; enforce `amphibious_capacity` bounds with atomic `sink_ships_in_task_force` (destroying excess embarked units in descending `UnitId` order) and `destroy_task_force`; block `FieldHq` removal with attached subordinates; restrict `reassign_command` to same-power `TheaterBranchCommand | FieldHq`; enforce one-way `capitulate_nation`.
- **Rationale:** Preserves minor-nation ship ownership across fleet disbandment without allowing cross-power custody confusion, eliminates >64-byte slug overflow, and prevents sunk-transport deadlocks during naval combat or capitulation.
- **Main Alternative & Trade-off:** Forbid assembling aligned-minor ships with controlling-power ships (stricter, prevents UK+Commonwealth or Axis+minor joint fleets under one Major Power) or drop excess embarked units in ascending `UnitId` order (arbitrary; descending order is deterministic and well-defined).
- **Affected Contracts / Cuts:** `sim_core`, `campaign_and_events`, `naval_and_air_ops`, `turn_engine`.
- **How to Revisit:** Adjust `assemble_task_force` custody check or embarked-loss tie-breaking inside `sim_core` mutators before Cut 10 builds on them.

### DEC-005 — `TurnAction` Reinforcement/Disembarkation Variants & Open `SimPhaseId`
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** High (wire ABI hashed into `PROTOCOL_ABI_VERSION` and PRNG stream keys)
- **Related Findings:** `sim_core` `REV-009`
- **Decision:** Add explicit `EconomyAction::ReinforceAirWing { air_wing_id }` and `NavalAirAction::DisembarkGroundUnit { task_force_id, unit_id, target_hex }` to `TurnAction`; keep `FieldHq` excluded from `CommandableEntityRef` in v1; define open `#[repr(transparent)] pub struct SimPhaseId(pub u16)` with cut-reserved ranges (`0..100` core/FoW, `100..200` ground, `200..300` economy, `300..400` campaign, `400..500` naval/air, `500..600` turn_engine), closed `SimDomainId` with `u8` framing tags, and `TaskForce`/`AirWing`/`Ship`/`AirEngagement` variants on `EntityRngKey`.
- **Rationale:** Explicit domain verbs (`ReinforceGroundUnit`, `RepairPortShip`, `ReinforceAirWing`) produce cleaner LLM JSON schemas than a polymorphic wrapper, while open `SimPhaseId(u16)` avoids coupling Cut 2 to downstream Cuts 4/11 phase schedules.
- **Main Alternative & Trade-off:** Unify ground/ship/air reinforcement into one `ReinforceEntity { target: RefitEntityRef }` variant (smaller enum, less descriptive for LLM prompts) or close `SimPhaseId` as an enum (creates premature cross-cut coupling).
- **Affected Contracts / Cuts:** `sim_core`, `economy_and_production`, `naval_and_air_ops`, `tactical_executor`, `agent_prompts_and_memory`, `wasm_bridge`, `packages/protocol-types`.
- **How to Revisit:** Modifying `TurnAction` regenerates `packages/protocol-types` and updates `PROTOCOL_ABI_VERSION`; safe before Cut 5/6 lock consumers.

### DEC-006 — Cut 2 `xtask` 5-DTO Export Closure & SDD-EGM v1.3.1 Adaptation
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** Medium (affects `scenario_schema` codegen derives and `packages/protocol-types` manifest)
- **Related Findings:** `sim_core` `REV-011`, `REV-015`, `REV-016`
- **Decision:** Restrict Cut 2 `crates/scenario_schema` opt-in `codegen` impls and `crates/xtask` exports strictly to the exact transitive closure of `AssetManifest` + `TurnAction` + `DomainEvent` + `MemoryEnvelope` + `RoleTopology`, deferring unreferenced `map.rs`/`NavalShipClass`/`HexId`/`MaterialId`/zone/attachment codegen derives to Cut 3 (`fog_of_war`); enforce `"additionalProperties": false` on `CommandNodeKind` and fail-closed `bigint`-token rejection directly inside `crates/xtask` `generate_in_memory()`; deduplicate `sim_core/design.md` and adapt it to SDD-EGM v1.3.1 (`sdd_impl_status: NOT_STARTED`, §4.1 `Deliverable Status`, single-tier §4.2 rows, retained §4.3.2 `Eval Scope: None`).
- **Rationale:** Keeps `packages/protocol-types` free of dead unreferenced schemas/TS files in Cut 2 while ensuring strict JSON Schema validation and passing `sdd_egm_concordance_lint.py --structure`.
- **Main Alternative & Trade-off:** Export all `scenario_schema` enums eagerly in Cut 2 (slightly fewer edits in Cut 3, but bloats Cut 2 ABI surface with dead types).
- **Affected Contracts / Cuts:** `scenario_schema` (codegen feature only), `sim_core`, `fog_of_war`, `xtask`, `packages/protocol-types`.
- **How to Revisit:** Cut 3 (`fog_of_war`) naturally adds the remaining `codegen` derives when `FowView`/`RenderSlice` reference them.

### DEC-007 — Align `architecture_brief.md` with Settled `sim_core` `REV-004` Forward-Only Mutations
- **Authority:** Elephant decision (delegated upfront by user, implementing prior settled human/Elephant `REV-004` override from commit `34e307a`)
- **Cut:** Cross-cut (`architecture_brief.md`, `sim_core`, `fog_of_war`, `llm_orchestrator`, `turn_engine`)
- **Impact:** High (cross-cut Stage 2 & mutation contract)
- **Related Findings:** `sim_core` `REV-004` (supersedes `RSK-045`, `RSK-066`, `RSK-072`, `RSK-119` Stage 2 rollback)
- **Decision:** Synchronize `docs/openspec/architecture_brief.md` (`CINV-4`, Section 2 Constraints, Section 3 Workspace/Lifecycle Table, and Section 5 `sim_core`/`turn_engine`) to reflect the prior settled `REV-004` override removing `WorldState::try_transact`, `Stage2StagingTx`, and dynamic CoW rollback wrappers in favor of strictly forward-only precondition-checked mutators. Retain map-frozen `Stage2ValidationView` validation with zero map reveals during Stage 2 until Stage 2 finishes and `fog_of_war` refreshes `FowView` once before Stage 3; on unrecoverable Stage 1/2 LLM failure, valid committed Stage 2a actions remain committed while failed analytical memory deltas are discarded and `FallbackPolicy` finishes the turn cleanly.
- **Rationale:** `sim_core/design.md` §3.2 explicitly noted `architecture_brief.md` `CINV-4` would be aligned after `REV-004`; leaving stale `try_transact` / Stage 2 rollback text in the brief creates false contradictions during `sim_core` Iteration 2 review and downstream Cut 3/7/11 drafting.
- **Main Alternative & Trade-off:** Keep `architecture_brief.md` unchanged and carry contradiction notes in every cut's triage log. Rejected because inconsistencies must be resolved at the owning design level.
- **Affected Contracts / Cuts:** `sim_core`, `fog_of_war`, `llm_orchestrator`, `turn_engine`.
- **How to Revisit:** Re-introducing transactional rollback would require restoring snapshot/CoW support in `sim_core` and reverting `REV-004` in `architecture_brief.md` and `sim_core/design.md`.

### DEC-008 — Coordinate-Free `RoleTopology` & Single-Source Persistence of `sides` and `power_roles`
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** High (`CINV-2` Fog-of-War boundary, `RoleTopology` wire schema, and `WorldDynamicState` checkpoint schema)
- **Related Findings:** `sim_core` `REV-017`, `REV-031`, `REV-033`
- **Decision:** Replace `CommandNodeKind` inside `RoleTopology::PowerRoleTopology::command_tree` with a coordinate-free `RoleCommandNodeKind { NationalHighCommand, TheaterBranchCommand }` (`#[serde(rename_all = "snake_case")]`), keeping on-map `FieldHq { hex }` nodes strictly inside `EntityState::command_nodes` projected per-side via Cut 3 `fog_of_war`; defer `scenario_schema::CommandNodeKind` `codegen` to Cut 3; move immutable `sides: BTreeMap<SideId, SideDef>` onto `Arc<StaticScenario>`; persist canonical `command_nodes` and `power_roles` in `EntityState`/`WorldDynamicState` (and hash `entities.power_roles`) while keeping `WorldState::role_topology` as a derived cache rebuilt on init/checkpoint load and refreshed on `align_or_spawn_minor_nation`.
- **Rationale:** Prevents unspotted enemy `FieldHq` coordinates from leaking through global `SimulationEngine::role_topology()` (`CINV-2`), eliminates `command_nodes <-> role_topology` checkpoint drift, and avoids persisting immutable `sides` in every checkpoint.
- **Main Alternative & Trade-off:** Keep `FieldHq` in `RoleTopology` and add per-side redaction. Rejected because `RoleTopology` is a global strategic staff-cycle structure that does not need tactical HQ coordinates (on-map HQs belong in `FowView`/`RenderSlice`).
- **Affected Contracts / Cuts:** `sim_core`, `fog_of_war`, `agent_prompts_and_memory`, `llm_orchestrator`, `match_protocol`, `wasm_bridge`, `packages/protocol-types`.
- **How to Revisit:** Adjust `RoleCommandNodeKind` before Cut 5/6 lock `packages/protocol-types`.

### DEC-009 — `tier: u8` Tech-Stat Resolution, Turn-1 `refit_tier` & Per-Domain Modifier Mapping
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** High (determines all combat, movement, range, and refit stat calculations across Cuts 4, 8, 10)
- **Related Findings:** `sim_core` `REV-019`
- **Decision:** Pass `tier: u8` directly into `StaticScenario::effective_{ground,naval,air}_stats` and `is_hex_in_airfield_range` using Cut 1's `unit_type.tech_track: Option<TechTrackId>` (cumulative `tier_modifiers[tier - 1]`; `tier == 0` when `None`), while `WorldState::*` convenience wrappers resolve a power's current `unlocked_tech_tier` and active units pass their own `refit_tier` (initialized at Turn 1 from `initial_tech_tiers`). Pin `i128` saturating bps formula, `speed_knots`/`movement_points` clamp `1..=u8::MAX`, `range_hexes` `1..=u16::MAX`, `sensor_range` `0..=u8::MAX`, combat/armor/AA/ASW/bombing `0..=u16::MAX`, and explicit per-domain modifier mappings.
- **Rationale:** Matches Cut 1 `scenario_schema::TechTrackDef` (which has no domain tag), makes paid `RefitEntity` upgrades affect combat/movement stats, and keeps Turn-1 `refit_tier` consistent with initial `movement_points_remaining`.
- **Main Alternative & Trade-off:** Pass `&BTreeMap<TechTrackId, u8>` into `StaticScenario::effective_*_stats` (forces callers to construct synthetic single-entry maps to evaluate active refitted entities).
- **Affected Contracts / Cuts:** `sim_core`, `fog_of_war`, `ground_and_supply`, `economy_and_production`, `naval_and_air_ops`.
- **How to Revisit:** Update stat formulas or clamps inside `crates/sim_core/src/tech.rs` before Cut 4/8/10 golden vectors lock.

### DEC-010 — `sim_core` Complete Encapsulated Mutators, Active-Only Mission State & `MemoryEnvelope` Owner Binding
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** Medium (public mutator surface and active state enums)
- **Related Findings:** `sim_core` `REV-018`, `REV-020`–`REV-030`, `REV-034`, `REV-035`
- **Decision:** Add complete forward-only mutators (`refresh_power_turn_readiness`, `set_ground_unit_mp_and_acted`, `set_task_force_ship_hp_and_xp`, `set_task_force_mp_and_acted`, atomic `relocate_port_ship`, `set_nation_morale_bps`, `set_nation_mobilization_bps`, `set_minor_alignment`); split active-only `ActiveConvoyMissionKind` / `ActiveAirDirectiveKind` enums so idle state is uniquely `None`; seed `next_entity_seq` above authored `dyn_*` suffixes with forward probing; reparent `FieldHq` minor/queue refs on `remove_field_hq` and prune `combat_support` on unit/ship/wing destruction; add `DiplomaticStatusView`-based `MemoryEnvelope::verify_for_owner` and raw-parse -> `verify()?` in `from_verified_json`; defer `scenario_schema::is_valid_key_string` export (`REV-034`) and `compute_world_state_hash`/`dilute_with_replacements` defensive guards (`REV-035`) to implementation.
- **Rationale:** Eliminates Turn-2 readiness deadlocks, `dyn_*` livelocks, dangling foreign keys, idle-state hash ambiguity, and cross-faction `MemoryEnvelope` slot confusion while preserving `INV-3` forward-only zero-partial-write atomicity.
- **Main Alternative & Trade-off:** Expose mutable fields publicly on `WorldState` (breaks `CINV-6` and `DynamicSpatialIndex` lockstep guarantees) or keep `Clear`/`StandDown` in persisted state (creates dual canonical hashes).
- **Affected Contracts / Cuts:** `sim_core`, `scenario_schema` (tiny additive `is_valid_key_string`), `ground_and_supply`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, `turn_engine`, `match_protocol`.
- **How to Revisit:** Adjust mutator signatures in `crates/sim_core` before Cuts 3–11 consume them.

### DEC-011 — `sim_core` Iteration 3 Contract Hardening & `scenario_schema::validate_canonical_bundle` Reuse
- **Authority:** Elephant decision (delegated upfront by user)
- **Cut:** `sim_core`
- **Impact:** Medium (adds read-only `scenario_schema::validate_canonical_bundle` + `is_valid_key_string`, crate-private `StaticScenario::initial_turn_setup`, non-capitulated belligerency parity, embarked-unit `field_hq_subordinates`, strategic-only `RoleTopology::CommandNodeSummary::children`, and complete mutator preconditions)
- **Related Findings:** `sim_core` `REV-039`–`REV-055`
- **Decision:** Keep `StaticScenario` sparse via `pub(crate) initial_turn_setup` (zero public exposure, zero dense hex copy); adopt Option A for `REV-040` (reject capitulated targets in `set_nation_belligerent_true`, propagate belligerency strictly to non-capitulated aligned minors, align `from_checkpoint` check accordingly); track embarked units in `field_hq_subordinates` and block `remove_field_hq` on any map or embarked subordinate; lock `RoleTopology::CommandNodeSummary::children` strictly to strategic nodes (zero `FieldHq` IDs); export additive read-only `validate_canonical_bundle` and `is_valid_key_string` from `crates/scenario_schema` (under `INV-7` preservation) so `StaticScenario::from_bundle` reuses Cut 1 validation without duplication; add 11 missing `scenario_schema` re-exports; rename `mark_acted` -> `has_acted` (unconditional assignment); lock `StaticHex` `HexDir::ALL` bit layout and `scale_bps_*`/`apply_modifier_bps_u16` formulas; defer `ts_rs::TypeVisitor` (`REV-052`) and `i64` supercover rasterization (`REV-053`) to implementation.
- **Rationale:** Closes every remaining constructor, checkpoint, `CINV-2`, `CINV-6`, and API-visibility gap without duplicating Cut 1's 4,273-line validator.
- **Main Alternative & Trade-off:** Propagate `belligerent = true` unconditionally to capitulated minors (`REV-040` Option B — simpler equality check, but mutating a capitulated nation's belligerency flag is semantically counterintuitive); duplicate Cut 1 validation inside `sim_core` (high drift risk).
- **Affected Contracts / Cuts:** `scenario_schema` (additive read-only helpers only), `sim_core`, Cuts 3–13.
- **How to Revisit:** Adjust inside `crates/sim_core` or `crates/scenario_schema` before Cut 3 (`fog_of_war`) builds on them.

### DEC-012 — Advance `sim_core` to `/sdd-egm-build` After 3 Full Goldfish Design Review Iterations
- **Authority:** Elephant decision (delegated upfront by user — explicit discretion beyond 3 re-reviews)
- **Cut:** `sim_core`
- **Impact:** Low (process pacing; 4-lens Test Audit and 7-lens Code Critic swarms still audit the build)
- **Related Findings:** `sim_core` `REV-001`–`REV-055` (all 55 findings triaged and remediated; 0 unresolved blockers; `sdd_egm_concordance_lint.py --structure` exit 0)
- **Decision:** Proceed directly to `/sdd-egm-build sim_core` after remediating all 17 Iteration 3 findings (`REV-039`–`REV-055`) rather than launching a 4th 7-lens design re-review.
- **Rationale:** `sim_core` has undergone 3 full 7-lens Goldfish reviews with zero relitigations, clean passes on physical grounding, implementation readiness, and conciseness, and every Iteration 3 fix was narrow and unambiguous. Further design-only re-review adds diminishing returns compared to Red/Green TDD + independent 4-lens Test Audit and 7-lens Code Critic swarms across the 15 remaining cuts.
- **Main Alternative & Trade-off:** Run Iteration 4 design review to flip `goldfish_review_report.md` frontmatter from `BLOCKED` to `PASSED` (~5–7% 5-hour quota cost). Not required since `/sdd-egm-build` works from `design.md` and `sdd_impl_status: VERIFIED` marks both Design and Built `[DONE]`.
- **Affected Contracts / Cuts:** `sim_core` build transition only.
- **How to Revisit:** Can invoke `/sdd-egm-review sim_core` if any `IMPASSE_SPEC_AMBIGUITY` surfaces during build.

### DEC-013 — Pin Canonical Binary Framing for `WorldStateHash`, `SimRngKey`, and `AiRngKey` (Cut-Local Amendment)
- **Authority:** Elephant decision (delegated upfront by user; cut-local amendment per SDD-EGM §Mid-Build Design Amendment on `ESCALATE_SPEC_CONFLICT`)
- **Cut:** `sim_core`
- **Impact:** High (determines exact cross-platform `WorldStateHash` and PRNG byte vectors across Windows, Linux, and `wasm32`)
- **Related Findings:** `sim_core` `TEST-001` (`SPEC_AMBIGUITY`), `TEST-009`, `TEST-010`
- **Decision:** Amend `docs/openspec/specs/sim_core/design.md` §2.4.2–§2.4.3 (strictly cut-local, zero cross-cut or `architecture_brief.md` changes) to pin big-endian primitives, `bool` (`0`/`1`), `Option` (`0`/`1`), `u32_be` length framing, declaration-order struct field traversal, and exact `u8` enum discriminants for `PlayableSide`, `NationId`, `CommandNodeKind`, `RoleArchetype`, `GroundUnitLocation`, `ActiveConvoyMissionKind`, `ActiveAirDirectiveKind`, `WeatherState`, and `EntityRngKey` across `WorldStateHash`, `SimRngKey`, and `AiRngKey`. Keep `TEST-009` and `TEST-010` unpinned in `design.md` §2.4.6 by matching contract-compliant `SimErrorCode` sets via `matches!` in tests rather than over-pinning incidental validation-order tie-breakers.
- **Rationale:** Resolves the `test_rigor` vs `test_fidelity` deadlock in `TEST-001`: Red-phase tests can now implement an independent binary SHA-256 reference hasher in `crates/sim_core/tests/common/mod.rs` and verify bit-identical native and `wasm32` parity (`CINV-1`, §4.3.1 item 3) without hardcoding undocumented byte layouts.
- **Main Alternative & Trade-off:** Leave byte framing unpinned and replace golden-vector tests with a native-vs-`wasm32` comparison harness (harder to run hermetically inside `cargo test` without an extra orchestration script, and leaves `WorldStateHash` byte layout unspecified for downstream PBEM/replay tooling).
- **Affected Contracts / Cuts:** `sim_core` internal hash/PRNG binary encoding (preserves all public Rust APIs and `packages/protocol-types` schemas).
- **How to Revisit:** Changing the binary framing before Cut 12 (`match_protocol`) requires bumping the domain separator (`v1` -> `v2`) or updating `sim_core` reference-hasher tests before any saved replays are published.

### DEC-014 — Confirmation 1 Approval for `sim_core` Green Phase After Test Audit Iteration 3 `APPROVED`
- **Authority:** Elephant decision (delegated upfront by user at Confirmation 1 gate)
- **Cut:** `sim_core`
- **Impact:** Low (build phase transition; zero contract changes)
- **Related Findings:** `sim_core` Test Audit Iter 1 (`ESCALATE_SPEC_CONFLICT` -> resolved by `DEC-013`), Iter 2 (`CHANGES_REQUESTED` -> all 10 Blockers/Majors resolved), Iter 3 (`APPROVED`, `0` Blockers, `0` Majors, `1` non-blocking Nit `TEST-001` deferred)
- **Decision:** Approve Confirmation 1 (`1. Proceed to Green Phase`), seal `.test_lock.json` (`LOCK_DIGEST: ccd42b9537cdb5630d1eafe0d18d450b55b37abdb341b18a3e396dae49a8e8d4` at commit `57cce62`), defer the single non-blocking Iter 3 Nit (`oracle_bps_draw` 12-line closure duplication across native/`wasm32`), and launch `sdd_egm_green_implementer`.
- **Rationale:** All 13 active test files (56 net-new Cut 2 tests) have achieved clean uncompacted full-audit coverage, True Red verification (`0/56` passing), and `APPROVED` status with zero Blockers/Majors.
- **Main Alternative & Trade-off:** Run a 4th test-audit round solely for a 12-line test closure Nit. Rejected to avoid unnecessary churn and quota cost after `APPROVED`.
- **Affected Contracts / Cuts:** `sim_core` Step 3 -> Step 4 build transition only.
- **How to Revisit:** Can factor `reference_draw_bps` into `common/reference.rs` if tests are ever unlocked in Step 4.5 or Step 5.

### DEC-015 — Confirmation 2 Approval for `sim_core` Step 5 Code Critic Swarm
- **Authority:** Elephant decision (delegated upfront by user at Confirmation 2 gate)
- **Cut:** `sim_core`
- **Impact:** Low (build phase transition; zero contract changes)
- **Related Findings:** None (`Step 4a` 100% PASS across all native, Windows NTFS junction, `wasm32`, `fmt`, 5x `clippy -D warnings`, `xtask check`, TypeScript 6.0.3, and Node ESM checks; `.test_lock.json` `TEST_LOCK_VERIFIED`)
- **Decision:** Approve Confirmation 2 (`1. Proceed to Code Critic Swarm`), commit the verified Green implementation locally, and dispatch the 7-lens `sdd_egm_synthesizer_code_critic` swarm over all 25 authored Cut 2 production files (`Cargo.toml`, `crates/sim_core/{Cargo.toml,src/**}`, `crates/scenario_schema/src/**`, `crates/xtask/{Cargo.toml,src/lib.rs}`).
- **Rationale:** Every locked test, Cut 1 baseline regression test (including all 8 Windows NTFS junction tests unsandboxed), `wasm32` parity test, dep-tree isolation check, clippy/fmt check, and generated-protocol check passed independently with zero test-lock tampering.
- **Main Alternative & Trade-off:** Re-run or refine Green before Code Critic. Unnecessary since 100% of §4.3.1 checks pass cleanly and the independent 7-lens Code Critic will identify any code-quality or contract defects systematically.
- **Affected Contracts / Cuts:** `sim_core` Step 4 -> Step 5 build transition only.
- **How to Revisit:** Step 5 Code Critic findings will route through fresh Green repair rounds as needed.

### DEC-016 — `sim_core` Code Critic Iteration 1 Triage Dispositions
- **Authority:** Elephant decision (delegated upfront by user; applying user's Code Review Policy)
- **Cut:** `sim_core`
- **Impact:** Medium (fixes 1 Blocker + 4 correctness Majors + 3 atomicity/hygiene Nits + 14 readability/modularity Majors; defers offline workspace dep bumps; rejects pure post-lock test-expansion demands)
- **Related Findings:** `sim_core` Code Critic Iter 1 `CODE-001`–`CODE-037`
- **Decision:**
  - **ACCEPTED (`CODE-001`, `CODE-002`, `CODE-004`, `CODE-005`, `CODE-009`, `CODE-015`–`CODE-022`, `CODE-024`–`CODE-030`, `CODE-032`–`CODE-037`):** Fix cross-power embarked unit capitulation guard (`CODE-001`), symmetric cross-power embarkation compatibility (`CODE-002`), aligned minor owner capitulation/belligerency check in `disband_task_force` (`CODE-004`), `unlocked_tech_tier >= initial_tech_tiers` monotonicity in `from_checkpoint` (`CODE-005`), diagonal/sloped supercover viewport test (`CODE-009`), atomicity/hygiene Nits (`CODE-029`, `CODE-030`, `CODE-032`), and all readability/duplication/modularity findings (`CODE-015`–`CODE-022`, `CODE-024`–`CODE-028`, `CODE-033`–`CODE-037`).
  - **ACCEPTED (MODIFIED) (`CODE-003`, `CODE-023`):** For `CODE-003`, accept the production fix rejecting non-empty `set_production_queue` on capitulated major powers (including aligned-minor items) with focused regression tests covering capitulated major + aligned-minor rejection and `vec![]` cleanup (without excessive redundant error permutations). For `CODE-023`, rename all private/local identifiers (`formatter`, `relative_path`, `relative_prefix`, `subdirectory`, `join_relative_path`, `entries_by_relative_path`) in `crates/xtask/src/lib.rs`, while preserving public Cut 1 brownfield symbols `pub const MANAGED_SUBDIRS` and `DriftItem::pub rel_path` (`INV-7`).
  - **DEFERRED (`CODE-006`, `CODE-031`):** Defer bumping `[workspace.dependencies]` `serde_json` (`1.0.154` -> `>= 1.0.157`) and `serde` (`1.0.229` -> `>= 1.0.230`) to a workspace-wide online dependency-refresh step. Cut 2 runs strictly offline against `--offline --locked` workspace pins inherited from Cut 1 (`design.md` §2.6), `raw_value` and `bool`-keyed JSON maps are unused in the workspace, and `serde 1.0.229` builds cleanly on pinned Rust `1.100.1`.
  - **REJECTED (`CODE-007`, `CODE-008`, `CODE-010`, `CODE-011`, `CODE-012`, `CODE-013`, `CODE-014`):** Reject pure post-lock test-expansion demands reporting zero production defects over an already 3-iteration Test-Audit-`APPROVED` test suite (per Code Review Policy: *"accept all code-review requests except demands for excessive additional tests"*).
- **Rationale:** Fixes every genuine state-integrity, diplomatic-symmetry, monotonicity, atomicity, and readability defect with focused additive regression tests while preserving offline `--locked` reproducibility and Cut 1 `xtask` public API stability (`INV-7`).
- **Main Alternative & Trade-off:** Bump `Cargo.lock` online right now (violates offline hermetic verification scope and changes Cut 1 locked pins without separate approval) or write 40+ repetitive negative error tests for `CODE-007`–`CODE-014` (violates Code Review Policy against excessive test expansion).
- **Affected Contracts / Cuts:** `sim_core` mutators/checkpoint (`CODE-001`–`CODE-005`), `xtask` internal hygiene (`CODE-032`), workspace `Cargo.toml`/`Cargo.lock` follow-up (`CODE-006`, `CODE-031`).
- **How to Revisit:** Run `cargo update -p serde -p serde_json` when online and refresh `Cargo.lock` + `design.md` §2.6 pins across workspace.

### DEC-017 — Confirmation 3 & Step 6 Finalization of Cut 2 (`sim_core`) as `VERIFIED`
- **Authority:** Elephant decision (delegated upfront by user at Confirmation 3 gate)
- **Cut:** `sim_core`
- **Impact:** Low (milestone finalization; unblocks Cut 3 `fog_of_war`)
- **Related Findings:** `sim_core` Code Critic Iter 2 (`APPROVED`, `0` Blockers, `0` Majors, `0` Nits, `0` compacted agents; 100% of 28 authored production files cleanly full-audited across Iter 1–2)
- **Decision:** Approve Confirmation 3 (`1. Proceed to Finalization`), set `sdd_impl_status: VERIFIED` and mark all 13 §4.1 deliverable checkboxes `[x]` in `docs/openspec/specs/sim_core/design.md`, set `sim_core` status to `Completed` in `docs/openspec/architecture_brief.md` Section 5, unlock `.test_lock.json`, retain `code_critic_report.md` and `test_audit_report.md` on disk, and advance immediately to Cut 3 (`fog_of_war`).
- **Rationale:** All 51 `sim_core` native tests, 88+16+5 `scenario_schema` tests, 14+3 `xtask` tests (including all 8 Windows NTFS junction tests unsandboxed), 3+5 `wasm32` parity tests, `fmt`, 5x `clippy -D warnings`, `xtask check`, TS 6.0.3 build, Node ESM smoke test, and 7-lens Code Critic Iter 2 passed 100% cleanly.
- **Main Alternative & Trade-off:** Run optional full-cut Code Critic sweep. Unnecessary because 100% of all 28 authored Cut 2 production files already achieved clean uncompacted `full`-mode audit coverage across Iteration 1 (`18` shard-1 files) and Iteration 2 (`13` shard-1/2 files).
- **Affected Contracts / Cuts:** Unblocks Cut 3 (`fog_of_war`) and all downstream simulation cuts.
- **How to Revisit:** Revert `sdd_impl_status` if any regression surfaces during downstream integration.

### DEC-018 — `fog_of_war` Visibility Rules, Type-Enforced Allowlist DTOs, Dirty-Chunk Digest Revisions & Session Architecture
- **Authority:** Elephant decision (delegated upfront by user across `/sdd-egm-draft-and-discuss fog_of_war` Phase 1 discovery and Stages 1–3 promotion)
- **Cut:** `fog_of_war`
- **Impact:** High (sets the `FowView`, `Stage2ValidationView`, `TheaterFowSlice`, `RenderSlice`, `TurnEventLog`, `CombatReport`, `DomainActionValidator`, `SimulationEngine`, and `ReplayObserverSession` contracts consumed by Cuts 4–16)
- **Related Findings:** `architecture_brief.md` `RSK-045`, `RSK-046`, `RSK-047`, `RSK-057`, `RSK-068`, `RSK-069`, `RSK-071`, `RSK-072`, `RSK-073`, `RSK-075`, `RSK-076`, `RSK-080`, `RSK-081`, `RSK-082`, `RSK-100`, `RSK-119`, `RSK-121`, `RSK-122`, `RSK-134`
- **Decision:**
  1. **Persistent Visibility Derivation:** Derive persistent visibility deterministically per active `SideId` from non-capitulated spawned nations on that side: owned land hexes (`radius 0`), owned cities/VPs/ports/airfields/depots (`FACILITY_SENSOR_RANGE = 1`), `FixedAttachmentState` (`1`), `FieldHq` (`1`), and `refit_tier`-adjusted `sensor_range` on land ground units (excluding embarked units), port ships, Task Forces (max over conserved ships), and air wings, unioned with `WorldState::transient_reveals` (`HexVisibility::{Unseen, Transient, Persistent}`).
  2. **Type-Enforced `CINV-2` Allowlist Split:** Separate `Detailed*View` (own-side / observer full operational state) from `Spotted*View` (enemy/other-side spotted contacts stripping `command_node_id`, `movement_points_remaining`, `has_acted`, `refit_tier`, `veterancy`, `embarked_ground_units`, `convoy_mission`, `directive`, and `FieldHq::parent`). Expose political `owner` on land hexes for map borders while masking `supply_level` strictly to own hexes and masking `infra_damage`, `air_interdiction`, `fort_level`, factories, and `mine_developed` to own or visible hexes. Represent `FowView::hexes` and `TheaterFowSlice::hexes` as sparse row-major sorted `Vec<FowHexView>` (avoiding string-keyed numeric JSON maps) and wrap all 64-bit wire integers in `SafeI64` (`u32` for revisions/counts) so zero `bigint` leaks to TypeScript.
  3. **Crate-Private `Serialize`-Only `RenderSlice` & Canonical Per-Chunk Revisions:** Keep `RenderSlice` fields private with `pub(crate) fn new`, zero `Deserialize` impl (preventing external forging), and `#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]`. Track per-side `state_revision: u32` and `chunk_revision: u32` inside lazy `FowTracker` via canonical SHA-256 digests over each chunk's projected viewing-side datum, guaranteeing revisions increment iff a `RenderSlice`-visible chunk datum changes for that side (zero side-channel leak on unspotted enemy moves) and synced panning queries stay strictly `O(viewport_chunks)`.
  4. **Dynamic `TheaterFowSlice` AO:** Compute each theater's AO dynamically as the union of anchor radii (`min(base_radius + ao_margin_hexes, MAX_THEATER_AO_RADIUS = 16)`, default margin `4`) around its live `FieldHq`s, attached units/ships/Task Forces/air wings, and queued production targets.
  5. **Compile-Time `&self` Read-Only Validation & `FowSession`:** Sync active-side `FowView` (or `Stage2ValidationView` during `Stage2Strategic`) inside reusable `FowSession` so `SimulationEngine::validate_action(&self, ...)` takes strictly `&self` with zero `WorldState` clone or mutation; enforce Stage 2 action partitioning (`Economy | Campaign | Ground::ReassignCommand` only) in `fog_of_war`'s harness; gate live observer projection on `victor.is_some()` while providing read-only `ReplayObserverSession` for Cut 12 `match_protocol`.
  6. **10-Root-DTO `xtask` Expansion:** Add opt-in `codegen` impls strictly on the newly referenced types in `scenario_schema` (`MaterialId`, `WeatherZoneId`, `SeaZoneId`, `AttachmentId`, `HexId`, `InitialAlignment`, `TerrainType`, `WeatherState`, `CommandNodeKind`) and `sim_core` (`VeterancyTier`, `HexRect`, `ActiveConvoyMissionKind`, `ConvoyMissionAssignment`, `ActiveAirDirectiveKind`), expanding `crates/xtask` to export all 10 root DTOs.
- **Rationale:** Enforces `CINV-2` at the Rust type level, closes `RSK-100` revision-leak edge cases mathematically via viewing-side chunk digests, eliminates duplicated FoW session code across `ReferenceEngine`/`GroundSliceEngine`/`turn_engine`, and keeps all 10 wire DTOs `bigint`-free and strictly Draft 2020-12 validated.
- **Main Alternative & Trade-off:** Maintain incremental `u16` per-hex ref-counts and per-field dirty flags across `WorldState` mutators (faster per-mutation updates on 1M-hex maps, but high drift/off-by-one risk across captures/capitulations/spawns and couples `sim_core` to FoW), or derive `Deserialize` on `RenderSlice` (would let external crates bypass the crate-private constructor invariant).
- **Affected Contracts / Cuts:** `fog_of_war`, `scenario_schema` (codegen-only), `sim_core` (codegen-only), `xtask`, `packages/protocol-types`, and all downstream Cuts 4–16.
- **How to Revisit:** Refine via `/sdd-egm-review fog_of_war` before Cut 3 Red tests lock; sensor radii constants and `DEFAULT_THEATER_AO_MARGIN_HEXES` remain single-constant adjustments prior to Cut 4/6 golden vectors.

### DEC-019 — `fog_of_war` Iteration 1 Goldfish Triage Dispositions (`REV-001`–`REV-042`)
- **Authority:** Elephant decision (delegated upfront by user; batched triage over all 42 Iteration 1 findings)
- **Cut:** `fog_of_war` (plus tiny additive read-only chunk-borrow & `CommandNodeState` codegen in `sim_core`, and 12-root-DTO `xtask` export)
- **Impact:** High (eliminates `FowTracker` stale-cache leaks, cross-turn log erasure, Stage 2 re-entry/visibility bypasses, `fired_one_shot_events` `CINV-2` leak, `Stage2ValidationView` dual-validator duplication, and `O(Actions × MapSize)` per-action hashing)
- **Related Findings:** `fog_of_war` `REV-001`–`REV-042` (`40` ACCEPTED, `2` DEFERRED_TO_IMPLEMENTATION [`REV-035`, `REV-036`], `0` REJECTED)
- **Decision:**
  1. **Owned `WorldState` `FowSession` & Guarded `FowTracker` (`REV-001`, `REV-002`, `REV-010`, `REV-014`, `REV-024`, `REV-031`):** `FowSession` owns `WorldState` directly with guarded mutation closures (`execute_action`, `mutate_world`, `complete_turn`) that pre-check revision/epoch overflow before mutation, auto-advance `world_epoch`, and back all `&self` read projections on `SimulationEngine` and `ReplayObserverSession` (adding `load_replay_snapshot(&mut self, world)` for monotonic replay scrubbing) via panic-free `std::sync::Mutex<FowTracker>` (`Send + Sync`, `wasm32`-clean). `FowTracker` binds to `ScenarioBundleHash`, streams strictly dynamic fields over additive read-only borrowed chunk accessors on `sim_core` (zero `BTreeSet` clones, zero `StaticHex` hashing), and computes chunk digests lazily on demand rather than inside headless `apply_action` loops.
  2. **Eager Per-Side Event/Combat Filtering & Cross-Turn Retention (`REV-003`, `REV-004`, `REV-019`):** Filter `AnnotatedDomainEvent` (carrying pre-mutation ownership attribution) and `RawCombatReport` (carrying `attacker_nations`/`defender_nations`) eagerly at emission time into isolated per-side drop-newest bounded buffers (`TurnEventLog`, `CombatReportLog`); clear strictly `completed_side_id`'s buffers on `end_turn()` so incoming sides keep all enemy-turn events/reports.
  3. **Airtight Monotonic Stage 2 Freeze & Unified `DomainActionValidator` (`REV-005`, `REV-006`, `REV-012`, `REV-013`, `REV-021`, `REV-022`, `REV-026`):** Replace `has_live_actions` with monotonic `TurnExecutionStage { TurnStart, Stage2Strategic, LiveExecution }`; serve active-side Stage 2 `fow_view`/`theater_fow_slice`/`render_slice` strictly from turn-start `frozen_fow` + `StaticScenario` + frozen chunk revisions and reject non-active-side Stage 2 queries with `StageViolation`; auto-exit Stage 2 on Stage 2 victory; collapse `Stage2ValidationView` to a map-frozen composite `FowView` newtype with `live_victor()` and single-method `DomainActionValidator::validate(&FowView, &StaticScenario, &TurnAction)`; replace lifetime-bound `CompositeActionValidator<'a>` with owned `Box<dyn DomainActionValidator + Send + Sync>`; preserve `ValidationError` (private fields, `&'static str` constructor only) inside `ApplyActionError::Validation`.
  4. **Tightened `CINV-2` Allowlist & Paid-Refit Alignment (`REV-007`, `REV-008`, `REV-015`, `REV-016`, `REV-018`, `REV-025`, `REV-027`, `REV-028`, `REV-029`, `REV-030`):** Remove `fired_one_shot_events` from `FowDiplomacyView`; gate own-hex/friendly visibility strictly on `spawned && !capitulated`; make political borders (`hex.owner`) explicitly Public (aligning `HexCaptured` and revision rules); exclude `Embarked` units from all `spotted_ground_units` and `allied_in_ao_ground_units`; reuse `sim_core::CommandNodeState`; confirm `entity.refit_tier` paid-refit sensor gating (`DEC-009`) for Cut 8 alignment; pin `ObserverView` + `CombatReportLog` in `crates/xtask`'s 12-root-DTO closure; fix `is_last_active_power_on_side` self-capitulation (`!exists(q on S: !q.capitulated && q > power)`); use saturating `TheaterFowSlice` AO radius math.
  5. **Complete `testkit` Signatures & Naval/Air Reference Ops (`REV-011`, `REV-017`):** Pin `ReferenceEngine`, `EngineCapabilities`, `ConformanceFixture`, and `run_simulation_engine_conformance_suite` signatures with `GroundAction::ReassignCommand` as universal Stage 2 baseline (Cut 4 `GroundSliceEngine` compatible) and minimal no-combat naval/air operations (`RSK-070` Cut 5 `tactical_executor` compatible).
- **Rationale:** Every accepted Blocker and Major resolves a concrete cross-cut correctness, `CINV-2` leak, performance, or ergonomics bug while simplifying downstream Cut 4–14 implementations (especially single-method `DomainActionValidator` and `&self` projections). Retaining the 3-column §4.2 table (`REV-040`) preserves SDD-EGM v1.3.1 structural linting.
- **Main Alternative & Trade-off:** Keep `&mut self` read projections without `Mutex` (forces mutable borrows on read-only AI/replay callers), mask `hex.owner` behind FoW (`REV-025` Option B — hides frontline territory borders on the strategic map), or trigger sensor upgrades passively on `unlocked_tech_tier` (`REV-018` Option B — inconsistent with `sim_core` `DEC-009` refit-tier stats).
- **Affected Contracts / Cuts:** `fog_of_war`, `sim_core` (tiny additive read-only chunk-borrow + `CommandNodeState` codegen), `scenario_schema` (codegen-only), `xtask`, `packages/protocol-types`, Cuts 4–16.
- **How to Revisit:** Verified by Iteration 2 Goldfish re-review prior to `/sdd-egm-build fog_of_war`.
