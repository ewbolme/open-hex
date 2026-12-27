# Open-Hex Elephant Decisions Ledger

> **Authority & Isolation Notice:** Every entry below is an **Elephant decision** made under upfront user delegation—never a fresh human sign-off. Adopted requirements live in each cut's `design.md` (or `architecture_brief.md` for cross-cut alignments). Do **not** pass this ledger to blind Goldfish reviewers or code/test auditors.

---

## High-Impact / Hard-to-Reverse Choices Flagged for Review

- **Prior Settled (`34e307a`, `REV-004`):** Eliminated `Stage2StagingTx`, `WorldState::try_transact`, and dynamic CoW rollback wrappers from `sim_core` in favor of strictly forward-only precondition-checked mutators (aligned across `architecture_brief.md` in `DEC-007`).
- **`DEC-002` (`sim_core`, `REV-005`):** Locked `WorldDynamicState` checkpoint encoding to `bundle_hash` + `nation_table` + compact `Vec<Option<NationSlot>>` and pinned Turn-1 defaults (`active_side = PlayableSide::Allies`, `next_entity_seq = 1`).
- **`DEC-003` (`sim_core`, `REV-006`):** Replaced positional `active_power_index: u16` with validated `active_power: MajorPowerId` and locked `MemoryEnvelope::payload_digest` to unprefixed lowercase 64-char hex `SHA-256(payload_utf8.as_bytes())`.
- **`DEC-005` (`sim_core`, `REV-009`):** Locked `TurnAction` wire ABI (`ReinforceAirWing`, `DisembarkGroundUnit`, `FieldHq` excluded from `CommandableEntityRef` in v1) and open `SimPhaseId(u16)` cut-reserved ranges.
- **`DEC-006` (`sim_core`, `REV-011`):** Locked Cut 2 `xtask` export scope strictly to the 5-DTO transitive closure (`AssetManifest`, `TurnAction`, `DomainEvent`, `MemoryEnvelope`, `RoleTopology`), deferring unreferenced `scenario_schema` codegen derives to Cut 3 (`fog_of_war`).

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
