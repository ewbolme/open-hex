---
sdd_spec_id: open_hex
sdd_review_verdict: BLOCKED
sdd_iteration: 3
responsive_agents:
  - sdd_egm_gb_yagni
  - sdd_egm_gb_algorithm
  - sdd_egm_gb_subsystem_dag
  - sdd_egm_gb_economics
  - sdd_egm_gb_migration
  - sdd_egm_gb_packaging
  - sdd_egm_gb_security
  - sdd_egm_gb_agentic_safety
dropped_agents: []
---

# Goldfish Architecture Swarm Report: Open-Hex (Iteration 3)

## Executive Summary

Iteration 3 audited `docs/openspec/architecture_brief.md` following the `RSK-071` `sim_core`/`fog_of_war` split, `RSK-066` 3-step live execution model, `RSK-040` immutable `MajorPower` `Side` model, `RSK-067`–`RSK-070` contract updates, and Section 2 Explicit Non-Goals (`RSK-001`–`RSK-071`).

* **Upstream Pre-Dispatch Pruning:** All 17 `CandidateCuts` declare `* **Archetype:** module` with zero `container_service` or `infra` cuts, so `sdd_egm_gb_sre` and `sdd_egm_gb_infrastructure` were pruned prior to dispatch and recorded under Clean Architectural Passes. All remaining 8 lenses (`sdd_egm_gb_yagni`, `sdd_egm_gb_algorithm`, `sdd_egm_gb_subsystem_dag`, `sdd_egm_gb_economics`, `sdd_egm_gb_migration`, `sdd_egm_gb_packaging`, `sdd_egm_gb_security`, `sdd_egm_gb_agentic_safety`) completed cleanly with zero dropouts.
* **Verdict (`BLOCKED`):** One new **🔴 Blocker** (`RSK-072`) emerged from the Interaction between `RSK-066` and `RSK-071`: Stage 2 strategic actions (`economy_and_production` unit deployments / sensor tech unlocks and `campaign_and_events` war declarations / breakaway spawns) mutate `WorldState` fields from which `fog_of_war` immediately derives persistent visibility, colliding with `CINV-4`/`RSK-066` Stage 2 snapshot rollback and `fog_of_war`'s `"zero rollback past a visibility-changing apply"` invariant.
* **Synthesized Findings (`RSK-072`–`RSK-118`):** 8 Macro Architecture findings (1 🔴 Blocker, 7 🟡 Major), 28 Candidate Cut Deferrals (15 🟡 Major, 13 🟢 Nit), 7 Relitigation findings (6 🟡 Major, 1 🟢 Nit), and 4 Minor Formatting & Mechanical Quality items (4 🟢 Nit).

---

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| RSK-072 | 🔴 Blocker | Algorithm, Agentic Safety | [CINV-4, RSK-066, Stage 2 Cuts] Stage 2 deployments, R&D unlocks, and diplomacy mutate visibility before Stage 2 rollback. | Defer Stage 2 visibility-mutating effects until after Stage 2 commits so rollback never crosses reveals. | ACCEPTED (MODIFIED) | Clarify CINV-4, fog_of_war, sim_core, and llm_orchestrator without adding deferred queues: Stage 2 validates and applies strategic actions sequentially against an unobserved staged WorldState snapshot using deterministic code (returning zero updated FowView or map reveals during staging; retry feedback uses only turn-start FowView and deterministic own-side rule errors, and deployments target friendly controlled cities/ports/airfields). Discarding an unobserved Stage 2 snapshot on failure leaks zero information and is always legal; fog_of_war's zero-rollback-past-visibility-reveal guard applies strictly to live execution where resulting FowView or contact events are observed (Stage 3), not to unobserved Stage 2 staging snapshots. fog_of_war refreshes FowView once when Stage 2 commits, right before Stage 3 begins. |
| RSK-073 | 🟡 Major | Algorithm | [fog_of_war, ground_and_supply, turn_engine] Transient recon-clear lifetime is unspecified, and RSK-034 contradicts RSK-067 cadence. | Clear each Side's transient reveals after its final round MajorPower turn and narrow RSK-034. | ACCEPTED | Supersedes RSK-034. (specifically its deferral of land weather/supply cadence to turn_engine, already owned by ground_and_supply per RSK-067). Specify in Section 3, fog_of_war, ground_and_supply, and turn_engine that fog_of_war clears Side S's transient recon/contact reveal set at the end of Side S's final MajorPower turn in the round (after IntelMemoryBank's deterministic sightings ledger updates from committed FowView), so allied powers on the same Side share recon/ambush reveals during their joint round half and ambushed units stay revealed for the rest of the turn. |
| RSK-074 | 🟡 Major | Algorithm | [sim_core, ground_and_supply, naval_and_air_ops, turn_engine] Per-battle CombatSupportInput clears and WorldState action_seq ownership are unwired. | Wire turn_engine per-battle CAS/bombardment clears for all ground combats and keep action_seq in WorldState. | [DEFERRED_TO_CUT: turn_engine] | Defer wiring turn_engine to invoke naval_and_air_ops Close Air Support / coastal shore-bombardment setup and per-battle CombatSupportInput clearing around every ground combat resolution (including SurpriseEncounter) into turn_engine's spec, and note storing action_seq inside sim_core::WorldState (covered by CINV-1 hashing and try_transact rollback). |
| RSK-075 | 🟡 Major | Agentic Safety | [CINV-2, RSK-040, sim_core, campaign_and_events] Neutral MajorPower pre-war turns and Neutral-to-Belligerent Side transitions are unspecified. | Assign immutable Sides with belligerent flags or specify atomic Neutral-to-Belligerent FowGrid and MemoryEnvelope reconciliation. | ACCEPTED (MODIFIED) | Model strictly two playable v1 sides (Allies: UK, US, USSR; Axis: European Axis, Japan) with >2 player sides / pre-war MajorPower FoW isolation deferred to v2: assign every playable MajorPower its permanent immutable historical Side at match start gated by a belligerent: bool flag (false while neutral pre-war so initially neutral MajorPowers run pre-war mobilization/production/R&D turns with war/combat actions gated until war entry sets belligerent = true) while sharing SideId-keyed Fog of War (FowView and transient reveals) with its Side even while belligerent == false; unaligned MinorNations (e.g., Turkey, Spain, Sweden) remain on isolated non-belligerent neutral Sides until war or alignment events attach them to Allies or Axis. |
| RSK-076 | 🟡 Major | Economics | [Section 3, sim_core, fog_of_war, turn_engine] TurnEventLog and CombatReport omit Section 3 lifecycle bounds, bloating WorldState. | Record TurnEventLog and CombatReport in Section 3 as turn-cleared outside hashed persistent WorldState. | [DEFERRED_TO_CUT: turn_engine] | Defer bounding TurnEventLog and CombatReport as turn-cleared per-turn outputs kept outside hashed persistent sim_core::WorldState checkpoints (Side-filtered by fog_of_war) into turn_engine's spec. |
| RSK-077 | 🟡 Major | Migration | [scenario_schema, sim_core, match_protocol] Strict deny_unknown_fields conflicts with major.minor forward compatibility and hash parity. | Lock major.minor direction per version tag and scope deny_unknown_fields cleanly across scenarios and PBEM. | ACCEPTED (MODIFIED) | Supersedes RSK-015, RSK-049. (specifically dropping major.minor backward/forward additive-default compatibility and minor-bump default elision in v1 while retaining version headers, BTreeMap<MaterialId, i64>, match_id/turn_seq/idempotency_key, and canonical MemoryEnvelope DTO ownership in sim_core). Require exact version equality in v1 across schema_version, protocol_version, ruleset_version, canonical_hash_version, memory_schema_version, and config_version (rejecting mismatched versions cleanly with an incompatible-version error), enabling strict #[serde(deny_unknown_fields)] across scenario manifests and match_protocol metadata with zero minor-bump elision or checkpoint-schema migration machinery (optional AssetManifest PNG override keys still fall back gracefully to procedural default NATO art per RSK-023/RSK-050). |
| RSK-078 | 🟡 Major | Packaging | [Build Pipeline, sim_core..wasm_bridge] Step 3-4 wasm-bindgen-cli lock, Cargo wasm32 runner, and offline wasm-opt are undeclared. | Pin wasm-bindgen-cli to Cargo.lock, configure the wasm32 Cargo runner, and disable or declare wasm-opt. | ACCEPTED | Declare wasm-bindgen-cli pinned to Cargo.lock's exact wasm-bindgen patch version and .cargo/config.toml's [target.wasm32-unknown-unknown] runner = 'wasm-bindgen-test-runner' in Section 3 workspace prerequisites and Build Pipeline Steps 3-4, and set wasm-opt = false in crates/wasm_bridge/Cargo.toml so v1 WebAssembly builds stay hermetic and offline without GitHub binary downloads. |
| RSK-079 | 🟡 Major | Packaging | [crates/xtask, scenario_schema..web_client] xtask lacks codegen feature gating and a workspace DTO package before Cut 14. | Gate schemars/ts-rs behind an opt-in codegen feature and emit DTOs into packages/protocol-types. | ACCEPTED | Gate schemars and ts-rs behind an opt-in Cargo 'codegen' feature on scenario_schema, sim_core, fog_of_war, and tactical_executor enabled solely by crates/xtask (excluded from Cargo workspace default-members so wasm32 builds never pull codegen crates via feature unification), and emit Build Pipeline Step 2 JSON Schemas and TypeScript DTOs into a dedicated zero-WASM workspace package packages/protocol-types imported by Cuts 6-7 (agent_prompts_and_memory, llm_orchestrator) and browser cuts (map_renderer, web_client) without adding a new candidate cut. |

#### RSK-072: Stage 2 Visibility-Mutating Actions Collide with `RSK-066` Rollback and `fog_of_war` Invariant
* **Scope**: `CINV-4`, `RSK-066`, `sim_core`, `fog_of_war`, `economy_and_production`, `campaign_and_events`, `llm_orchestrator`
* **What's Wrong**: `CINV-4` and `RSK-066` assume Stage 2 strategic actions perform zero Fog-of-War reveals so Stage 2a/2b can apply sequentially against a staged snapshot and roll back cleanly to `FallbackPolicy` on failure, while `fog_of_war::SimulationEngine` enforces `"zero rollback past a visibility-changing apply"` via before/after visibility comparison. However, `economy_and_production` (unit deployments, sensor-affecting `unlocked_tech_tier` advances) and `campaign_and_events` (war declarations, control transfers, `MinorNation` spawns) trigger immediate derived visibility refreshes in `fog_of_war` during Stage 2, meaning a Stage 2b failure after a Stage 2a visibility change either leaks reveals and violates `SimulationEngine` or deadlocks recovery.
* **How to Fix**: Partition Stage 2 staging so actions strictly validate/reserve budgets and enqueue pending deployments, R&D unlocks, and diplomatic/spawn transitions with zero map-visibility mutations; execute visibility-changing Stage 2 effects atomically inside `turn_engine` strictly after Stage 2 commits and before Stage 3 starts.

#### RSK-073: Unspecified `Side` vs. Round Lifetime for `fog_of_war` Transient Reveals and Stale `RSK-034` Cadence Deferral
* **Scope**: `fog_of_war`, `ground_and_supply`, `turn_engine`, `RSK-034`, `RSK-057`, `RSK-067`, `RSK-069`
* **What's Wrong**: `fog_of_war`'s transient recon/contact reveal set is declared `"turn-cleared"` at `ground_and_supply`'s land-cadence `phase_id` without specifying whether clearing runs per `MajorPower`, per `Side`, or at round end, or turn-start vs. turn-end—breaking either intra-`Side` multi-power sharing, symmetric reveal duration, or off-turn defensive `SurpriseEncounter`/`ZocContact` visibility. Simultaneously, `RSK-034` still defers weather/supply cadence to `turn_engine`, contradicting `RSK-067`.
* **How to Fix**: Specify that `fog_of_war` clears `Side S`'s transient reveal set at the end of `Side S`'s final `MajorPower` turn in the round (after `IntelMemoryBank`'s deterministic sightings ledger updates from committed `FowView`), and update `RSK-034` to reflect `RSK-067` land cadence ownership in `ground_and_supply`.

#### RSK-074: Unwired Per-Battle `CombatSupportInput` Resets and Unspecified `action_seq` Transaction Ownership
* **Scope**: `sim_core`, `ground_and_supply`, `naval_and_air_ops`, `turn_engine`, `CINV-1`, `RSK-048`, `RSK-069`
* **What's Wrong**: Section 3 assigns `CombatSupportInput` clears (`per battle/turn`) to `naval_and_air_ops`, which `ground_and_supply` cannot invoke directly, yet `turn_engine`'s `DomainEvent` routing omits per-battle CAS/shore-bombardment setup and clear hooks around explicit ground attacks and `SurpriseEncounter` combats. Additionally, `CINV-1` keys PRNG streams by `action_seq` without locking `action_seq` inside `sim_core::WorldState` (covered by `try_transact` and canonical hashing), risking PRNG drift across Stage 2 rollbacks or rejected `validate_action` calls.
* **How to Fix**: Require `turn_engine` to invoke `naval_and_air_ops` CAS/bombardment setup and per-battle `CombatSupportInput` clearing around every ground combat resolution (including `SurpriseEncounter`), and store `action_seq` inside `sim_core::WorldState`.

#### RSK-075: Unspecified Neutral-to-Belligerent `MajorPower` War-Entry `Side` and `MemoryEnvelope` Transition
* **Scope**: `CINV-2`, `RSK-040`, `sim_core`, `fog_of_war`, `campaign_and_events`, `match_protocol`, `web_client`
* **What's Wrong**: `RSK-040` makes a `MajorPower`'s `Side` immutable once at war and places unaligned neutrals on isolated non-belligerent `Side`s while `turn_engine` runs `"active belligerent Sides -> active MajorPowers"`. Initially neutral `MajorPower`s (e.g., USA, USSR) lack an explicit rule for pre-war mobilization/R&D turns and the one-way `Neutral -> Belligerent` transition across `FowGrid`, `TurnEventLog`, `MemoryEnvelope` keying (`MajorPowerId` vs. `SideId`), and `web_client` Staff Inspector visibility.
* **How to Fix**: Either assign every `MajorPower` its immutable `Side` at match start gated by a `belligerent: bool` flag (isolating non-belligerent visibility until war entry so `Side` never changes), or key `MemoryEnvelope` strictly by `MajorPowerId` and define atomic `FowGrid`/`TurnEventLog`/Staff Inspector reconciliation in `campaign_and_events` and `turn_engine` on war entry.

#### RSK-076: Unbounded `TurnEventLog` and `CombatReport` Lifecycle Omitted from Section 3
* **Scope**: Section 3 Shared-Field Lifecycle Table, `sim_core`, `fog_of_war`, `turn_engine`, `RSK-069`
* **What's Wrong**: Section 3 documents lifecycle and reset hooks for weather, supply, interdiction, CAS, and transient recon, but omits `TurnEventLog` and `CombatReport`. If accumulated inside `sim_core::WorldState`, `try_transact` snapshots, `CINV-1` SHA-256 hashing, checkpoints, and replay keyframes grow `O(Turns)`.
* **How to Fix**: Add `TurnEventLog` and `CombatReport` to Section 3's Shared-Field Lifecycle Table as turn-cleared (or bounded sliding-window) state stored outside hashed persistent `WorldState` checkpoints.

#### RSK-077: `#[serde(deny_unknown_fields)]` Conflicts with `major.minor` Forward Compatibility and `scenario_bundle_hash` Parity
* **Scope**: `scenario_schema`, `sim_core`, `match_protocol`, `RSK-015`, `RSK-049`, `RSK-056`
* **What's Wrong**: `RSK-015` and `RSK-049` specify `major.minor` additive defaults across version tags, `RSK-050` specifies ignoring unknown keys on compatible majors, and `RSK-056` mandates `#[serde(deny_unknown_fields)]` on `match_protocol` metadata structs—breaking `1.0` vs. `1.1` PBEM peer interoperability while leaving backward-only vs. forward-tolerant direction unspecified for `scenario_schema` (where ignoring unknown fields would diverge `scenario_bundle_hash`).
* **How to Fix**: Lock `schema_version`, `memory_schema_version`, and `config_version` as backward-only (`payload.minor <= supported.minor`, rejecting higher minor payloads cleanly), and either apply the same rule to `protocol_version` or scope `#[serde(deny_unknown_fields)]` to credential/`baseUrl` denylist validation on compatible-major PBEM envelopes.

#### RSK-078: Undeclared `wasm-bindgen-cli` Patch Lock, Cargo Runner, and Offline `wasm-opt` Rules
* **Scope**: Build Pipeline Steps 3–4, `sim_core` through `wasm_bridge`, `RSK-039`, `RSK-070`
* **What's Wrong**: Step 3 mandates `wasm-bindgen-test` on Node 22 LTS from Cut 2 onward and Step 4 runs `wasm-pack build`, yet workspace prerequisites omit `wasm-bindgen-cli` (which must match `Cargo.lock`'s `wasm-bindgen` patch version exactly), `.cargo/config.toml`'s `[target.wasm32-unknown-unknown] runner = "wasm-bindgen-test-runner"`, and offline `wasm-opt` handling (otherwise `wasm-pack` attempts GitHub downloads).
* **How to Fix**: Declare `wasm-bindgen-cli` pinned to `Cargo.lock`'s `wasm-bindgen` version and `.cargo/config.toml`'s `wasm32` runner in workspace prerequisites, and either declare `binaryen`/`wasm-opt` or set `wasm-opt = false` in `crates/wasm_bridge/Cargo.toml` for hermetic builds.

#### RSK-079: `crates/xtask` Lacks `codegen` Feature Gating and an Early `pnpm` DTO Package Before Cut 14
* **Scope**: `crates/xtask`, `scenario_schema`, `sim_core`, `fog_of_war`, `tactical_executor`, `agent_prompts_and_memory`, `llm_orchestrator`, `wasm_bridge`, `map_renderer`, `web_client`, `RSK-037`, `RSK-039`
* **What's Wrong**: Step 2 generates JSON Schemas (`schemars`) and TS types (`ts-rs`) into an unnamed directory while excluding them from `.wasm`; without an explicit opt-in Cargo feature gate and workspace `default-members` exclusion for `xtask`, Cargo feature unification pulls `schemars`/`ts-rs` into `wasm32` builds, and strict `pnpm` workspaces require a dedicated package for Cuts 6–7 before Cut 14 `wasm_bridge` exists.
* **How to Fix**: Gate `schemars`/`ts-rs` behind an opt-in `codegen` feature on `scenario_schema`, `sim_core`, `fog_of_war`, and `tactical_executor` enabled only by `crates/xtask` (excluded from `default-members`), and emit Step 2 schemas and TS DTOs into a dedicated zero-WASM workspace package (e.g., `packages/protocol-types`).

---

### Table 2: Candidate Cut Deferrals (`[DEFERRED_TO_CUT: <slug>]`)

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| RSK-080 | 🟡 Major | Algorithm, Economics | [fog_of_war] Optional FoW caching and unscoped before/after comparisons risk quadratic cost and missed reveals. | [DEFERRED_TO_CUT: fog_of_war] Mandate chunk-scoped caching and compare 16x16 dirty effective visibility plus new sightings. | [DEFERRED_TO_CUT: fog_of_war] | Defer keeping internal Fog-of-War caching optional for v1 simplicity (per RSK-071) while ensuring fog_of_war's before/after Stage 3 visibility comparison checks effective visibility (persistent union transient_reveals) plus newly exposed enemy entities/events into fog_of_war's spec. |
| RSK-081 | 🟡 Major | Economics | [fog_of_war, wasm_bridge, llm_orchestrator] Monolithic FowView and unbounded TheaterFowSlice cause full-map copy overhead. | [DEFERRED_TO_CUT: fog_of_war] Expose 16x16 chunked FowView revisions and bound TheaterFowSlice to theater AO and sightings. | [DEFERRED_TO_CUT: fog_of_war] | Defer bounding TheaterFowSlice strictly to the theater's area of operations, command subtree, and sightings inside fog_of_war's spec while keeping 16x16 chunked FowView revision accessors optional for v1 simplicity (consistent with RSK-047; web_client renders from RenderSlice). |
| RSK-082 | 🟡 Major | Security | [fog_of_war, wasm_bridge, web_client] Full-map observer projection is gated only in web_client UI state. | [DEFERRED_TO_CUT: fog_of_war] Enforce terminal-match or replay-handle preconditions for observer projection inside fog_of_war and wasm_bridge. | [DEFERRED_TO_CUT: fog_of_war] | Defer enforcing terminal end-of-match or read-only match_protocol replay session preconditions for the full-map observer projection inside Rust fog_of_war (forwarded through turn_engine and wasm_bridge) rather than relying solely on web_client UI state into fog_of_war's spec. |
| RSK-083 | 🟡 Major | Economics | [match_protocol, wasm_bridge] Uncompressed TurnAction history bloats saves, and LRU keyframes lack WASM RAM bounds. | [DEFERRED_TO_CUT: match_protocol] Compress binary TurnAction history and enforce a hard byte ceiling on LRU keyframes. | [DEFERRED_TO_CUT: match_protocol] | Defer storing TurnAction history and hash chains in compact binary+compressed form inside saves and enforcing an explicit WebAssembly RAM byte ceiling on match_protocol's LRU replay keyframe cache into match_protocol's spec. |
| RSK-084 | 🟡 Major | Migration | [match_protocol, sim_core] Missing checkpoint_schema_version and eager Serde hydration break fallback and raw-byte digests. | [DEFERRED_TO_CUT: match_protocol] Add checkpoint_schema_version and verify raw-byte MemoryEnvelope digests prior to typed hydration. | REJECTED | Moot under RSK-077: v1 enforces exact version match across protocol_version, schema_version, memory_schema_version, ruleset_version, canonical_hash_version, and config_version with zero minor-bump hydration or checkpoint-schema migration fallback. |
| RSK-085 | 🟡 Major | Packaging | [match_protocol, wasm_bridge] Checkpoint compression omits pure-Rust, zero-C-sys dependency rules for wasm32 builds. | [DEFERRED_TO_CUT: match_protocol] Mandate pure-Rust zero-sys compression such as flate2 rust_backend or lz4_flex in match_protocol. | [DEFERRED_TO_CUT: match_protocol] | Defer mandating pure-Rust zero-C-sys compression (e.g., flate2 with default-features = false and rust_backend/miniz_oxide, or lz4_flex) inside match_protocol's spec so wasm_bridge builds cleanly for wasm32-unknown-unknown. |
| RSK-086 | 🟡 Major | Migration | [scenario_schema, turn_engine] Startup skips ruleset_version/canonical_hash_version checks, and AssetManifest hash exclusion is unstated. | [DEFERRED_TO_CUT: scenario_schema] Validate ruleset_version/canonical_hash_version at match load and exclude AssetManifest from scenario_bundle_hash. | [DEFERRED_TO_CUT: scenario_schema] | Defer validating exact ruleset_version and canonical_hash_version equality at scenario load and explicitly excluding visual AssetManifest/asset_manifest_version metadata from canonical scenario_bundle_hash (so local PNG art overrides do not break play-by-email hashes) into scenario_schema's spec. |
| RSK-087 | 🟡 Major | Migration | [tactical_executor, llm_orchestrator, wasm_bridge] Stdio host lacks abi_version(), and single-shot TS seam blocks live stepping. | [DEFERRED_TO_CUT: tactical_executor] Enforce abi_version() on stdio startup and expose live EngineTransport step-loop hooks. | [DEFERRED_TO_CUT: tactical_executor] | Defer enforcing the exact-fingerprint abi_version() handshake on tactical_executor's Cuts 1-7 JSON-lines stdio host startup and keeping live EngineTransport validate_action/apply_action step-loop hooks exposed alongside the v1 in-Rust fast path into tactical_executor's spec. |
| RSK-088 | 🟡 Major | Packaging | [tactical_executor, fog_of_war, wasm_bridge] Stdio binary and testkit wiring risk leaking native I/O into wasm32. | [DEFERRED_TO_CUT: tactical_executor] Gate stdio binary behind stdio-host/non-wasm32 and isolate testkit in dev-dependencies. | [DEFERRED_TO_CUT: tactical_executor] | Defer gating tactical_executor's native stdio host binary behind required-features = ['stdio-host'] and non-wasm32 target dependencies and isolating fog_of_war/testkit strictly inside [dev-dependencies] into tactical_executor's spec. |
| RSK-089 | 🟡 Major | Economics | [llm_orchestrator] Loopback model tiering thrashes GPU VRAM, and unpartitioned ceilings starve later powers. | [DEFERRED_TO_CUT: llm_orchestrator] Disable model tiering under concurrency=1 loopback GPUs and partition ceilings per MajorPower. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer automatically disabling per-role model tiering when concurrency = 1 is active on local loopback GPU endpoints (avoiding VRAM weight thrashing) and partitioning token/wall-clock ceilings per MajorPower turn alongside an outer round cap into llm_orchestrator's spec. |
| RSK-090 | 🟡 Major | Packaging | [llm_orchestrator, wasm_bridge, web_client] Strict pnpm blocks optional wasm_bridge imports, and asset paths are CWD-fragile. | [DEFERRED_TO_CUT: llm_orchestrator] Declare wasm-bridge as optional peerDependency, split tsconfig, and add explicit path flags. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer declaring @open-hex/wasm-bridge as an optional peerDependency, splitting browser and Node tsconfig files with a zero-node:* assertion, and resolving web_client/dist and scenarios/europe_atlantic via explicit --web-dist/--scenario-dir flags with import.meta.url fallback into llm_orchestrator's spec. |
| RSK-091 | 🟡 Major | Security | [llm_orchestrator] 127.0.0.1 server narrows Host checks and omits canonical static path containment. | [DEFERRED_TO_CUT: llm_orchestrator] Enforce Host on all routes, fail closed on null Origin, and check realpath. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer enforcing Host == 127.0.0.1:<port> across all launcher routes, failing closed on missing/'null' Origin headers on proxy routes, and enforcing canonical realpath root containment on static file serving into llm_orchestrator's spec. |
| RSK-092 | 🟡 Major | Agentic Safety | [llm_orchestrator, agent_prompts_and_memory] RSK-053 sightings schedule misses Stage 3 reveals and leaves Stage 1 stale. | [DEFERRED_TO_CUT: llm_orchestrator] Update and compact deterministic sightings before Stage 1 and after Stage 3/fallback. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer updating and compacting IntelMemoryBank's deterministic code-tracked sightings ledger unconditionally from committed FowView before Stage 1 and after Stage 3 commits (as well as after FallbackPolicy turns, before Side-end transient reveal clearing per RSK-073) into llm_orchestrator's spec. |
| RSK-093 | 🟡 Major | Security, Agentic Safety | [llm_orchestrator, match_protocol, web_client] Shared transport omits x-api-key, userinfo, HTTP error-body, and fallback-cause scrubbing. | [DEFERRED_TO_CUT: llm_orchestrator] Strip userinfo, expand auth headers, and scrub credential literals from error bodies. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer stripping URL userinfo, expanding redacted headers (x-api-key, api-key, Authorization, x-goog-api-key), and scrubbing configured runtime credential literals from upstream HTTP error bodies, rejected redirects, logs, UI errors, and RSK-035 fallback telemetry into llm_orchestrator's spec. |
| RSK-094 | 🟡 Major | Packaging | [wasm_bridge, web_client] wasm-pack targets lack initWasm() wrappers, and web_client/dist omits wasm_bridge_bg.wasm. | [DEFERRED_TO_CUT: wasm_bridge] Commit thin web/nodejs wrappers exporting initWasm() and emit wasm_bridge_bg.wasm into web_client/dist. | [DEFERRED_TO_CUT: wasm_bridge] | Defer committing thin web and nodejs wrapper entrypoints in packages/wasm-bridge exporting uniform async initWasm(): Promise<void> under conditional exports and ensuring web_client's build emits/copies wasm_bridge_bg.wasm into web_client/dist into wasm_bridge's spec. |
| RSK-095 | 🟢 Nit | Subsystem DAG | [turn_engine, tactical_executor] turn_engine soak tests use tactical_executor without a declared dev-test dependency. | [DEFERRED_TO_CUT: turn_engine] Declare tactical_executor as dev-dependencies only or host combined soak tests in standard_ai. | [DEFERRED_TO_CUT: turn_engine] | Defer declaring tactical_executor strictly under [dev-dependencies] on turn_engine (or hosting combined multi-domain soak tests in standard_ai) into turn_engine's spec. |
| RSK-096 | 🟢 Nit | Subsystem DAG, Agentic Safety | [scenario_schema, sim_core, tactical_executor, web_client] Stage 2 DTO ownership and match-setup max_llm_major_powers checks are blurred. | [DEFERRED_TO_CUT: scenario_schema] Clarify Stage 2 DTO ownership and enforce max_llm_major_powers at match setup too. | REJECTED | Dropped for v1 simplicity: Stage 2 DTO ownership and runtime max_llm_major_powers bounds are already covered adequately under RSK-012 and RSK-041. |
| RSK-097 | 🟢 Nit | Algorithm | [sim_core] R&D composite entity_id key packing and overflow-safe checked integer arithmetic need locking. | [DEFERRED_TO_CUT: sim_core] Lock collision-free R&D entity_id packing and checked/widening integer arithmetic in sim_core. | [DEFERRED_TO_CUT: sim_core] | Defer locking collision-free (major_power_id, tech_track_id) PRNG key packing and checked/saturating/i128 widening integer arithmetic across simulation crates into sim_core's spec. |
| RSK-098 | 🟢 Nit | Algorithm | [ground_and_supply] Friendly-occupied transit halt edges and chained Field HQ supply loops need specification. | [DEFERRED_TO_CUT: ground_and_supply] Reject terminal friendly-occupied moves while permitting transit and enforce 2-pass non-chaining HQ supply. | [DEFERRED_TO_CUT: ground_and_supply] | Defer rejecting moves whose terminal FowView hex is friendly-occupied (allowing friendly transit only) and separating primary supply sources from Field HQ re-projection in two-pass non-chaining Dijkstra into ground_and_supply's spec. |
| RSK-099 | 🟢 Nit | Algorithm | [economy_and_production] Largest-Remainder factory rounding under heterogeneous recipes risks negative raw-material stockpiles. | [DEFERRED_TO_CUT: economy_and_production] Cap rounded-up Leontief material consumption strictly against remaining stockpiles in economy_and_production. | [DEFERRED_TO_CUT: economy_and_production] | Defer capping rounded-up Leontief factory material consumption strictly against remaining stockpiles so deficits never produce negative stockpiles into economy_and_production's spec. |
| RSK-100 | 🟢 Nit | Algorithm | [fog_of_war] state_revision dirty-chunk stamps must reflect all RenderSlice changes, not solely visibility masks. | [DEFERRED_TO_CUT: fog_of_war] Update per-side state_revision stamps whenever any RenderSlice-visible chunk datum changes. | [DEFERRED_TO_CUT: fog_of_war] | Defer incrementing per-side state_revision / dirty-chunk stamps whenever any RenderSlice-visible chunk datum changes for the viewing side (units, damage, interdiction, supply, weather, or visibility) into fog_of_war's spec. |
| RSK-101 | 🟢 Nit | Economics | [agent_prompts_and_memory] Analytical and strategic memory banks omit UTF-8 byte caps alongside entry counts. | [DEFERRED_TO_CUT: agent_prompts_and_memory] Enforce deterministic per-entry and total UTF-8 byte limits during memory compaction. | [DEFERRED_TO_CUT: agent_prompts_and_memory] | Defer enforcing deterministic per-entry and per-bank UTF-8 byte caps alongside entry counts during memory compaction into agent_prompts_and_memory's spec. |
| RSK-102 | 🟢 Nit | Economics | [map_renderer] Concurrent AssetManifest PNG atlas decoding spikes transient memory before VRAM budget checks. | [DEFERRED_TO_CUT: map_renderer] Decode and upload PNG atlases sequentially against cumulative GPU VRAM budget. | REJECTED | Dropped for v1 simplicity: desktop PCs under trusted-mods v1 scope do not require mandating sequential PNG atlas decoding in the macro brief. |
| RSK-103 | 🟢 Nit | Security | [match_protocol] Compressed WorldState checkpoints omit an explicit maximum decompressed byte-size cap. | [DEFERRED_TO_CUT: match_protocol] Enforce a bounded max decompressed byte limit on compressed WorldState checkpoints. | REJECTED | Dropped for trusted-friends v1 scope: adversarial decompressed save-bomb caps are unnecessary in v1. |
| RSK-104 | 🟢 Nit | Security, Migration | [web_client] Text-only DOM omits PBEM/validator error surfaces, href/src sinks, and config_version tests. | [DEFERRED_TO_CUT: web_client] Extend text-only DOM to all error panels, ban mod href/src, and test config_version. | REJECTED | Dropped as redundant under trusted-mods v1 scope (CINV-5 already enforces default text-only DOM rendering and RSK-077 already enforces exact config_version matching). |
| RSK-105 | 🟢 Nit | Agentic Safety | [tactical_executor] Newly generated Stage 3 plan DTOs lack Rust-side subtree-ownership defense-in-depth. | [DEFERRED_TO_CUT: tactical_executor] Apply Rust-side subtree-ownership validation uniformly to all incoming Stage 3 plan DTOs. | [DEFERRED_TO_CUT: tactical_executor] | Defer applying Rust-side command-subtree ownership validation uniformly to all incoming Stage 3 OperationalPlan, AirDirectivePlan, and NavalMissionPlan DTOs into tactical_executor's spec. |
| RSK-106 | 🟢 Nit | Agentic Safety, Migration | [llm_orchestrator] Stage 3 ceiling AbortSignal cancellation, config_version checks, and apply-error exclusion are implicit. | [DEFERRED_TO_CUT: llm_orchestrator] Abort expired Stage 3 barrier calls, verify config_version, and exclude raw apply errors. | [DEFERRED_TO_CUT: llm_orchestrator] | Defer canceling expired in-flight Stage 3 HTTP calls via AbortSignal at the RSK-043 barrier, verifying exact config_version mismatch handling (RSK-077), and excluding raw WorldState apply error strings from FowView-only retry prompts into llm_orchestrator's spec. |
| RSK-107 | 🟢 Nit | Packaging | [scenario_schema] .openhex zip timestamps vary across OSes, and SPDX package headers are unstandardized. | [DEFERRED_TO_CUT: scenario_schema] Normalize .openhex archive timestamps/order and declare MIT OR Apache-2.0 across manifests. | REJECTED | Dropped for v1 simplicity: scenario_bundle_hash already hashes parsed ScenarioBundle structures rather than raw .zip archive bytes, and workspace SPDX MIT OR Apache-2.0 is already documented in Section 3. |

#### RSK-080: Chunk-Scoped FoW Caching and Effective Before/After Comparison Scope (`fog_of_war`)
* **Scope**: `fog_of_war`, `turn_engine`, `tactical_executor`, `standard_ai` (`RSK-066`, `RSK-071`, `RSK-045`)
* **What's Wrong**: `RSK-071` makes internal FoW caching optional and requires `SimulationEngine` to detect visibility changes via before/after visibility comparison on every Stage 3 action; without chunk-scoped caching this degrades to $O(\text{Actions} \cdot (U \cdot R^2 + \text{MapHexes}))$, and checking only persistent `FowGrid` misses `apply_recon_sweep`/`ZocContact`/`SurpriseEncounter` transient reveals or newly exposed units.
* **How to Fix**: Require `fog_of_war`'s spec to maintain an internal `16x16` chunk/sensor cache and compare `16x16` dirty effective visibility (`persistent ∪ transient_reveals`) plus newly exposed enemy entities/events.

#### RSK-081: Chunked `FowView` Revision Transport and AO-Bounded `TheaterFowSlice` (`fog_of_war`)
* **Scope**: `fog_of_war`, `wasm_bridge`, `agent_prompts_and_memory`, `llm_orchestrator`, `web_client` (`RSK-047`)
* **What's Wrong**: `fog_of_war` specifies `16x16` chunking and `state_revision` only for `RenderSlice`—not `FowView`—and never bounds `TheaterFowSlice` to the theater's AO, causing `O(MapHexes)` WASM/stdio copies on every move, retry, and prompt.
* **How to Fix**: Expose `16x16` chunked accessors and per-chunk revision stamps on `FowView`, drive `web_client` map inspection from `RenderSlice` plus targeted queries, and bound `TheaterFowSlice` in `fog_of_war` strictly to theater AO chunks, command subtree, and sightings.

#### RSK-082: Engine-Enforced Completed-Match/Replay Gate on Full-Map Observer Projection (`fog_of_war`)
* **Scope**: `fog_of_war`, `turn_engine`, `wasm_bridge`, `web_client` (`CINV-2`, `RSK-022`)
* **What's Wrong**: Full-map observer projection is explicitly `"mode-gated in web_client"` rather than enforced in `fog_of_war` / `wasm_bridge`, allowing any UI bug or direct caller to expose hidden enemy `WorldState` mid-match.
* **How to Fix**: Enforce terminal end-of-match or read-only `match_protocol` replay session preconditions inside `fog_of_war` (forwarded through `turn_engine` and `wasm_bridge`).

#### RSK-083: Compact Compressed `TurnAction` History and WASM Byte Cap on Replay LRU Keyframes (`match_protocol`)
* **Scope**: `match_protocol`, `wasm_bridge` (`RSK-021`, `RSK-049`, `RSK-056`)
* **What's Wrong**: `WorldState` checkpoints are compressed, but full turn-0 `TurnAction` history lacks a compact binary/compressed requirement (`100+ MB` JSON over long campaigns) and `match_protocol`'s LRU replay keyframe cache lacks a WASM linear-memory byte ceiling.
* **How to Fix**: Store `TurnAction` history and hash chains in compact binary+compressed form inside saves, and bound `match_protocol`'s LRU replay keyframe cache by an explicit byte ceiling (e.g., `<= 64–128 MB`).

#### RSK-084: `checkpoint_schema_version` Header and Raw-Byte `MemoryEnvelope` Framing (`match_protocol`)
* **Scope**: `match_protocol`, `sim_core` (`RSK-049`, `RSK-056`)
* **What's Wrong**: Save containers lack a dedicated `checkpoint_schema_version` independent of `protocol_version` (blocking turn-0 replay fallback on non-additive checkpoint changes), and typing `MemoryEnvelope` directly inside Serde structs hydrates defaults before raw-byte digest verification can run.
* **How to Fix**: Add `checkpoint_schema_version` to checkpoint records and frame persisted `MemoryEnvelope`s as `(memory_schema_version, raw_payload_bytes, payload_digest)` verified prior to typed deserialization.

#### RSK-085: Pure-Rust, Zero-C-`-sys` Compression Constraint for `match_protocol` (`match_protocol`)
* **Scope**: `match_protocol`, `wasm_bridge` (`RSK-039`, `RSK-056`)
* **What's Wrong**: `match_protocol` checkpoint compression lacks `RSK-039`'s zero-C-`-sys` constraint, risking native C compiler dependencies (`zstd-sys`, etc.) and `wasm32` compilation failures in `wasm_bridge`.
* **How to Fix**: Mandate pure-Rust compression (`flate2` with `default-features = false, features = ["rust_backend"]`/`miniz_oxide` or `lz4_flex`) in `match_protocol` and verify zero `-sys` crates in `wasm_bridge`'s lockfile tree.

#### RSK-086: Match-Startup `ruleset_version`/`canonical_hash_version` Validation & `AssetManifest` Hash Exclusion (`scenario_schema`)
* **Scope**: `scenario_schema`, `turn_engine`, `wasm_bridge`, `RSK-049`, `RSK-050`, `RSK-060`
* **What's Wrong**: `scenario_schema` omits match-startup validation of `ruleset_version` and `canonical_hash_version`, and fails to exclude visual `AssetManifest`/`asset_manifest_version` overrides from `scenario_bundle_hash` (risking PBEM hash divergence when peers use local PNG art or `RSK-050` unknown-key fallbacks).
* **How to Fix**: Validate exact `ruleset_version`/`canonical_hash_version` equality against engine constants at scenario load, and exclude visual `AssetManifest` metadata from `scenario_bundle_hash`.

#### RSK-087: Stdio Host `abi_version()` Handshake and Interactive Step-Loop Seam on `TacticalExecutor` (`tactical_executor`)
* **Scope**: `tactical_executor`, `llm_orchestrator`, `wasm_bridge` (`RSK-015`, `RSK-037`, `RSK-066`)
* **What's Wrong**: `tactical_executor`'s Cuts 1–7 JSON-lines stdio host lacks `wasm_bridge`'s mandatory `abi_version()` startup handshake, and a one-shot `executePlan(plan, staticFowView)` TS seam cannot convey mid-execution `SurpriseEncounter`/`ZocContact` reveals to post-v1 TS LLM tactical executors.
* **How to Fix**: Mandate `abi_version()` handshake on stdio host startup and expose `EngineTransport`'s interactive `validate_action`/`apply_action` step loop alongside the v1 in-Rust fast path.

#### RSK-088: Feature/Target Gating for Stdio `[[bin]]` and `[dev-dependencies]` Isolation for `testkit` (`tactical_executor`)
* **Scope**: `tactical_executor`, `fog_of_war`, `wasm_bridge` (`RSK-037`, `RSK-070`)
* **What's Wrong**: Without feature and target gating, `tactical_executor`'s native stdio binary or `fog_of_war/testkit` wiring can leak native I/O or test fixtures into `wasm32` library builds.
* **How to Fix**: Gate `tactical_executor`'s stdio `[[bin]]` behind `required-features = ["stdio-host"]` + `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` and keep `fog_of_war/testkit` strictly in `[dev-dependencies]`.

#### RSK-089: Loopback `concurrency = 1` Model-Tiering Pinning and Per-MajorPower Ceiling Partitioning (`llm_orchestrator`)
* **Scope**: `llm_orchestrator` (`RSK-041`, `RSK-009`)
* **What's Wrong**: Per-role model tiering under `concurrency = 1` loopback GPUs thrashes VRAM weights and evicts KV-caches across role switches, while unpartitioned round ceilings allow early Major Powers to starve later powers.
* **How to Fix**: Automatically disable per-role model tiering when `concurrency = 1` is active on loopback endpoints, and partition token/wall-clock ceilings per Major Power turn alongside an outer round cap.

#### RSK-090: Strict-`pnpm` Optional `wasm-bridge`, Browser/Node `tsconfig` Split, and Explicit Asset Paths (`llm_orchestrator`)
* **Scope**: `llm_orchestrator`, `wasm_bridge`, `web_client` (`RSK-037`, `RSK-038`)
* **What's Wrong**: Strict non-hoisted `pnpm` blocks importing `@open-hex/wasm-bridge` unless declared; shared `tsconfig` risks `node:*` imports leaking into browser bundles; and CWD-relative `web_client/dist`/`scenarios/europe_atlantic` paths break across invocations.
* **How to Fix**: Declare `@open-hex/wasm-bridge` as an optional `peerDependencies` entry (or compose in a post-Cut-14 runner), separate browser/Node `tsconfig`s with a zero-`node:*` assertion, and resolve asset paths via `--web-dist`/`--scenario-dir` flags with `import.meta.url` fallback.

#### RSK-091: Unconditional `Host` Enforcement, Closed `Origin` Checks, and Static Path Containment (`llm_orchestrator`)
* **Scope**: `llm_orchestrator` (`RSK-038`, `CINV-3`)
* **What's Wrong**: Limiting `Host == 127.0.0.1:<port>` to proxy routes exposes static routes to DNS rebinding, missing `realpath`/prefix checks on static routes risk local file read escapes, and missing/`"null"` `Origin` headers need explicit fail-closed rejection.
* **How to Fix**: Enforce `Host == 127.0.0.1:<port>` across all launcher routes, fail closed on missing/`"null"` `Origin` on proxy routes, and enforce canonicalized `realpath` root containment rejecting `..`, backslashes, NUL bytes, and external symlinks.

#### RSK-092: Pre-Stage-1 and Post-Stage-3 Sightings Ledger Update Schedule (`llm_orchestrator`)
* **Scope**: `llm_orchestrator`, `agent_prompts_and_memory` (`CINV-7`, `RSK-053`)
* **What's Wrong**: Updating `IntelMemoryBank`'s deterministic sightings ledger only before Stage 2a and after `FallbackPolicy` loses Stage 3 `tactical_executor` moves, `apply_recon_sweep`, and `SurpriseEncounter`/`ZocContact` reveals before turn-clear and leaves Stage 1 Theater reports stale.
* **How to Fix**: Update and compact the deterministic code-tracked sightings ledger unconditionally from committed `FowView` before Stage 1 and after Stage 3 commits (as well as after `FallbackPolicy` turns).

#### RSK-093: Comprehensive Header, URL `userinfo`, HTTP Error-Body, and Fallback-Cause Secret Scrubbing (`llm_orchestrator`)
* **Scope**: `llm_orchestrator`, `match_protocol`, `web_client` (`CINV-3`, `RSK-035`, `RSK-054`)
* **What's Wrong**: Scrubber rules omit `x-api-key`, `api-key`, URL `userinfo`, echoed provider keys inside upstream HTTP 4xx/5xx error bodies, rejected 3xx redirects, and `RSK-035` fallback cause strings.
* **How to Fix**: Strip `userinfo`, expand redacted headers (`x-api-key`, `api-key`, `Authorization`, `x-goog-api-key`), and scrub all configured runtime credential literals from error bodies, redirects, logs, UI errors, and `RSK-035` telemetry.

#### RSK-094: Thin ESM/CJS `initWasm()` Wrapper Entrypoints and `wasm_bridge_bg.wasm` Bundling (`wasm_bridge`)
* **Scope**: `wasm_bridge`, `web_client` (`RSK-039`)
* **What's Wrong**: Raw `wasm-pack --target web` (`__wbg_init`) and `--target nodejs` (CJS) outputs do not export `initWasm()` or share compatible ESM/CJS module metadata, and `web_client/dist` will 404 without `wasm_bridge_bg.wasm` emitted alongside the bundle.
* **How to Fix**: Commit thin TS/JS `web` and `nodejs` wrappers in `packages/wasm-bridge` exposing `initWasm(): Promise<void>` under conditional `"exports"` and ensure `web_client`'s build copies/emits `wasm_bridge_bg.wasm` into `web_client/dist`.

#### RSK-095: Declared `[dev-dependencies]` Scope for `turn_engine` Multi-Domain Soak Tests (`turn_engine`)
* **Scope**: `turn_engine`, `tactical_executor`, `standard_ai` (`RSK-070`)
* **What's Wrong**: `turn_engine` runs multi-domain soak tests exercising `tactical_executor` without declaring it as a dev-only test dependency.
* **How to Fix**: Document `tactical_executor` strictly as `[dev-dependencies]` on `turn_engine` or host the combined multi-domain soak tests in `standard_ai` (or the `RSK-026` harness).

#### RSK-096: Stage 2 DTO Placement Precision and Match-Setup `max_llm_major_powers` Check (`scenario_schema`)
* **Scope**: `scenario_schema`, `sim_core`, `tactical_executor`, `llm_orchestrator`, `web_client` (`RSK-012`, `RSK-041`)
* **What's Wrong**: Stage 2 strategic-order DTOs appear inconsistently across `tactical_executor` paragraphs vs. `sim_core::TurnAction`, and static `scenario_schema` validation cannot check runtime LLM controller assignments for `max_llm_major_powers`.
* **How to Fix**: Align Stage 2 strategic-order DTO ownership cleanly in `sim_core`/`tactical_executor`, distinguish static scenario caps from runtime orchestrator limits, and enforce `max_llm_major_powers` during `web_client`/CLI match setup.

#### RSK-097: Composite R&D PRNG `entity_id` Packing and Overflow-Safe Integer Math (`sim_core`)
* **Scope**: `sim_core` (`CINV-1`, `RSK-058`)
* **What's Wrong**: `(major_power_id, tech_track_id)` R&D keys pack two IDs into a single `entity_id` tuple slot without an explicit encoding rule, and debug vs. release integer overflow behavior differs unless guarded.
* **How to Fix**: Lock collision-free `(major_power_id, tech_track_id)` key encoding and mandate `checked_*`/`saturating_*`/`i128` widening intermediates across simulation crates in `sim_core`.

#### RSK-098: Friendly-Occupied Transit Halt Edges and Two-Pass Field HQ Supply (`ground_and_supply`)
* **Scope**: `ground_and_supply` (`RSK-042`, `RSK-044`, `CINV-6`)
* **What's Wrong**: Permitting `SurpriseEncounter` halt on friendly-occupied terminal targets would violate `CINV-6` single-unit-per-hex occupancy, and chaining Field HQs inside single-pass multi-source Dijkstra risks positive-feedback supply loops.
* **How to Fix**: Reject moves whose terminal `FowView` hex is friendly-occupied (allowing friendly transit only) and separate primary supply sources from Field HQ re-projection in two-pass or non-chaining Dijkstra.

#### RSK-099: Leontief Largest-Remainder Stockpile Conservation Cap (`economy_and_production`)
* **Scope**: `economy_and_production` (`RSK-058`)
* **What's Wrong**: Rounding up fractional factories via Largest Remainder across heterogeneous `BTreeMap<MaterialId, i64>` recipes could slightly exceed remaining material stockpiles if uncapped.
* **How to Fix**: Cap rounded-up Leontief factory material consumption against remaining stockpile $S_m$ in `economy_and_production`'s spec so deficits never produce negative stockpiles.

#### RSK-100: Complete `state_revision` Dirty-Chunk Trigger Scope (`fog_of_war`)
* **Scope**: `fog_of_war`, `map_renderer` (`RSK-046`)
* **What's Wrong**: Updating per-side `state_revision` / dirty-chunk stamps solely on visibility-mask changes would leave cached WebGL2 chunks stale after unit moves, `hex.infra_damage`, `hex.air_interdiction`, or `hex.supply_level` changes.
* **How to Fix**: Specify in `fog_of_war` that per-side `state_revision` / dirty-chunk stamps increment whenever any `RenderSlice`-visible datum in that chunk changes for the viewing side.

#### RSK-101: Per-Entry and Total UTF-8 Byte Caps on Analytical and Strategic Memory (`agent_prompts_and_memory`)
* **Scope**: `agent_prompts_and_memory`, `match_protocol` (`CINV-7`, `RSK-055`)
* **What's Wrong**: Entry-count caps without UTF-8 byte limits allow verbose LLM prose in `StrategicMemoryBank` or `IntelMemoryBank`'s analytical layer to bloat `MemoryEnvelope`s.
* **How to Fix**: Enforce deterministic per-entry and per-bank UTF-8 byte caps during compaction in `agent_prompts_and_memory`.

#### RSK-102: Sequential PNG Atlas Decoding Against GPU VRAM Budget (`map_renderer`)
* **Scope**: `map_renderer` (`RSK-023`, `RSK-052`)
* **What's Wrong**: Decoding all `4096x4096` PNG atlases (`64 MB` RGBA each) concurrently before checking the cumulative GPU VRAM budget causes avoidable transient memory spikes.
* **How to Fix**: Decode and upload `AssetManifest` PNG sprite atlases sequentially against `map_renderer`'s cumulative VRAM budget, falling back cleanly to procedural NATO art once hit.

#### RSK-103: Maximum Decompressed Byte Cap on Compressed `WorldState` Checkpoints (`match_protocol`)
* **Scope**: `match_protocol` (`RSK-056`)
* **What's Wrong**: Compressed `WorldState` checkpoints in save files lack an explicit decompressed byte-size limit to guard against corrupted or bomb payloads.
* **How to Fix**: Enforce a bounded maximum decompressed byte cap when reading compressed `WorldState` checkpoints in `match_protocol`.

#### RSK-104: Error-Surface Text-Only DOM, `href`/`src` Ban, and `config_version` Testing (`web_client`)
* **Scope**: `web_client` (`CINV-5`, `RSK-038`)
* **What's Wrong**: `web_client`'s text-only DOM rule omits PBEM/scenario-validator error diagnostics and URL attributes (`href`/`src`), and its Verification Invariant omits `config_version` mismatch rejection/reset tests.
* **How to Fix**: Extend text-only DOM rendering to all error surfaces, ban mod/LLM strings from `href`/`src` attributes, and add `config_version` mismatch tests in `web_client`.

#### RSK-105: Uniform Rust-Side Subtree-Ownership Validation on All Stage 3 DTOs (`tactical_executor`)
* **Scope**: `tactical_executor` (`CINV-4`, `RSK-059`)
* **What's Wrong**: `tactical_executor` re-validates `repeat-prior-plan` fallback goals against `FowView` and subtree ownership while relying on TypeScript for newly generated Stage 3 plans.
* **How to Fix**: Apply subtree-ownership validation inside Rust `tactical_executor` uniformly to all incoming `OperationalPlan`, `AirDirectivePlan`, and `NavalMissionPlan` DTOs.

#### RSK-106: `AbortSignal` Barrier Cancellation, `config_version` Tests, and `apply`-Error Exclusion (`llm_orchestrator`)
* **Scope**: `llm_orchestrator` (`CINV-2`, `RSK-041`, `RSK-043`)
* **What's Wrong**: Uncompleted parallel Stage 3 HTTP calls at ceiling expiry are not explicitly canceled at the `RSK-043` barrier; `config_version` mismatch handling lacks invariant coverage; and `FowView`-only retry prompts must exclude raw staged `WorldState` `apply` error strings.
* **How to Fix**: Cancel expired in-flight Stage 3 HTTP requests via `AbortSignal` at the `RSK-043` barrier, verify `config_version` mismatch rejection/reset, and construct retry feedback solely from schema and `fog_of_war::validate_action` diagnostics.

#### RSK-107: Reproducible `.openhex` Zip Metadata Normalization and Workspace SPDX Headers (`scenario_schema`)
* **Scope**: `scenario_schema`, Workspace `Cargo.toml` / `packages/*/package.json` (`RSK-016`, `RSK-060`)
* **What's Wrong**: Standard zip tools embed host OS timestamps/permissions into `.openhex` archives, and `MIT OR Apache-2.0` package manifest metadata is implied rather than standardized across Cargo/pnpm manifests.
* **How to Fix**: Sort `.openhex` archive entries by `/` path with fixed timestamps (`1980-01-01T00:00:00Z`) and standardize `license = "MIT OR Apache-2.0"` across `Cargo.toml` and `packages/*/package.json`.

---

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| RSK-108 | 🟡 Major | Subsystem DAG | [llm_orchestrator, wasm_bridge] Re-argues RSK-037 placement of full-game CLI inside Cut 7 llm_orchestrator. | Settled in RSK-037: llm_orchestrator composes wasm_bridge at runtime without DAG cycles. | REJECTED | Settled in RSK-037: llm_orchestrator composes wasm_bridge at runtime without DAG cycles (strict-pnpm wiring tracked separately in RSK-090). |
| RSK-109 | 🟡 Major | YAGNI | [tactical_executor, ground_and_supply, fog_of_war] Re-argues eliminating Cuts 1-7 stdio host, GroundSliceEngine, and testkit. | Settled in RSK-036, RSK-037, RSK-070, and RSK-071 for Cut 7 vertical-slice playability. | REJECTED | Settled in RSK-036, RSK-037, RSK-070, and RSK-071 for Cut 7 vertical-slice playability and shared conformance testing. |
| RSK-110 | 🟡 Major | YAGNI | [scenario_schema, sim_core, llm_orchestrator] Re-argues hard-coding 3-stage staff cycles and removing RoleTopology/D_max. | Settled in RSK-033, RSK-036, RSK-041, and RSK-071 for configurable staff topologies. | REJECTED | Settled in RSK-033, RSK-036, RSK-041, and RSK-071 for configurable staff-cycle topologies with 3-stage default. |
| RSK-111 | 🟡 Major | YAGNI | [sim_core, fog_of_war] Re-argues removing fog_of_war before/after visibility-comparison rollback guard and try_transact. | Settled in RSK-066 and RSK-071 to enforce zero rollback past visibility changes. | REJECTED | Settled in RSK-066, RSK-071, and RSK-072 (guard applies strictly to observed live execution in Stage 3; Stage 2 uses unobserved snapshot rollback). |
| RSK-112 | 🟡 Major | YAGNI | [scenario_schema, sim_core, economy_and_production] Re-argues replacing BTreeMap<MaterialId, i64> and Leontief math with scalar i64. | Settled in RSK-015, RSK-051, RSK-058, and Section 2 Explicit Non-Goals. | REJECTED | Settled in RSK-015, RSK-051, RSK-058, and Section 2 Explicit Non-Goals. |
| RSK-113 | 🟡 Major | YAGNI | [match_protocol, scenario_schema, llm_orchestrator] Re-argues dropping config_version, sparse checkpoint history, and version headers. | Settled in RSK-015, RSK-049, RSK-050, and RSK-056 versioned compatibility contracts. | REJECTED | Settled in RSK-015, RSK-049, RSK-050, RSK-056, and simplified to exact-match version checks in RSK-077. |
| RSK-114 | 🟢 Nit | YAGNI | [ground_and_supply] Re-argues removing the deferred dynamic shortest-path-tree supply optimization option. | Settled in RSK-044: full-map Dijkstra vs. exact dynamic invalidation stays deferred to ground_and_supply. | REJECTED | Settled in RSK-044: choosing full-map Dijkstra vs. exact dynamic invalidation stays deferred to ground_and_supply's spec. |

#### RSK-108: Relitigation of `llm_orchestrator` Runtime Composition of `wasm_bridge` (`RSK-037`)
* **Scope**: `llm_orchestrator`, `wasm_bridge`
* **What's Wrong**: Re-argues moving the full-game headless CLI out of Cut 7 `llm_orchestrator` into a separate post-Cut-14 package due to milestone ordering.
* **How to Fix**: Disarmed as relitigation of `RSK-037` (which placed the CLI inside `llm_orchestrator` composing `wasm_bridge` at runtime without DAG cycles; strict-`pnpm` dependency wiring is tracked separately under `RSK-090`).

#### RSK-109: Relitigation of Cuts 1–7 Stdio Host, `GroundSliceEngine`, and `fog_of_war::testkit` (`RSK-036`/`RSK-037`/`RSK-070`/`RSK-071`)
* **Scope**: `tactical_executor`, `ground_and_supply`, `fog_of_war`, `wasm_bridge`
* **What's Wrong**: Re-argues removing `tactical_executor`'s JSON-lines stdio host binary, `GroundSliceEngine`, and `testkit` engine scaffolding to avoid dual Rust-to-TS transports.
* **How to Fix**: Disarmed as relitigation of `RSK-036`, `RSK-037`, `RSK-070`, and `RSK-071`, which intentionally established the Cuts 1–7 land-only vertical slice and `testkit` conformance harness.

#### RSK-110: Relitigation of Configurable Staff-Cycle Topology (`RoleTopology`, `D_max`, `RSK-036`/`RSK-041`)
* **Scope**: `scenario_schema`, `sim_core`, `agent_prompts_and_memory`, `llm_orchestrator`
* **What's Wrong**: Re-argues hard-coding the single 3-stage cycle and removing `RoleTopology` DAG validation, `D_max`, and topology-generic `TurnAction` partitioning.
* **How to Fix**: Disarmed as relitigation of `RSK-033`, `RSK-036`, `RSK-041`, and `RSK-071`, which relaxed `CINV-7` to configurable staff-cycle topologies with the 3-stage cycle as v1 default.

#### RSK-111: Relitigation of `fog_of_war` Before/After Visibility-Comparison Rollback Guard (`RSK-066`/`RSK-071`)
* **Scope**: `sim_core`, `fog_of_war`
* **What's Wrong**: Re-argues deleting `fog_of_war`'s before/after visibility-comparison rollback guard and `WorldState::try_transact` transaction support.
* **How to Fix**: Disarmed as relitigation of `RSK-066` and `RSK-071` (while the actual Stage 2 visibility-mutation collision is tracked separately as Blocker `RSK-072`).

#### RSK-112: Relitigation of `BTreeMap<MaterialId, i64>` and Leontief Factory Scaling (`RSK-015`/`RSK-051`/`RSK-058`)
* **Scope**: `scenario_schema`, `sim_core`, `economy_and_production`
* **What's Wrong**: Re-argues collapsing `BTreeMap<MaterialId, i64>` and `i128` Leontief scaling to a scalar `raw_materials: i64`.
* **How to Fix**: Disarmed as relitigation of `RSK-015`, `RSK-051`, `RSK-058`, and Section 2 Explicit Non-Goals.

#### RSK-113: Relitigation of Version Matrix, Sparse Checkpoint History, and `config_version` (`RSK-015`/`RSK-049`/`RSK-056`)
* **Scope**: `match_protocol`, `scenario_schema`, `llm_orchestrator`, `web_client`
* **What's Wrong**: Re-argues dropping `config_version`, logarithmic sparse checkpoint history, and additive `major.minor` compatibility metadata.
* **How to Fix**: Disarmed as relitigation of `RSK-015`, `RSK-049`, `RSK-050`, and `RSK-056`.

#### RSK-114: Relitigation of Dynamic Shortest-Path-Tree Supply Option (`RSK-044`)
* **Scope**: `ground_and_supply`
* **What's Wrong**: Re-argues prematurely removing the optional exact dynamic edge-cut / shortest-path-tree invalidation option from `ground_and_supply`.
* **How to Fix**: Disarmed as relitigation of `RSK-044`, which explicitly deferred selecting between full-map Dijkstra and exact dynamic invalidation to `ground_and_supply`'s spec.

---

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| RSK-115 | 🟢 Nit | Subsystem DAG | [Section 4: RSK-037, RSK-067] Historical Summary Hazard text cites pre-RSK-071 cut indices. | Add [pre-RSK-071 cut numbering] notes or keep archival hazard summaries clearly labeled. | REJECTED | Prior-round Section 4 archival Summary Hazard cells remain immutable per brief rules. |
| RSK-116 | 🟢 Nit | YAGNI | [fog_of_war] Line 295 retains stale cross-Side visibility-transfer wording on breakaway spawns. | Reword line 295 so persistent visibility refreshes cleanly per Side from WorldState. | ACCEPTED | Reword fog_of_war Verification Invariant (line 295) so persistent visibility refreshes cleanly per Side from WorldState without orphaned or cross-Side leaked visibility. |
| RSK-117 | 🟢 Nit | YAGNI, Subsystem DAG | [wasm_bridge, llm_orchestrator] Line 458 uses stale dry-run wording, and lines 149/350 duplicate wasm_bridge crates. | Use read-only validate_action on line 458 and align lines 149/350 with line 354. | ACCEPTED | Update wasm_bridge line 458 from 'dry-run checks' to 'read-only validate_action checks' and align llm_orchestrator lines 149 and 350 to 'wasm_bridge (bundling match_protocol and standard_ai)' matching line 354. |
| RSK-118 | 🟢 Nit | Migration | [match_protocol, Section 4: RSK-032] PBEM vs. save headers blur on lines 429-431, and RSK-032 omits RSK-040. | Clarify memory_schema_version applies to saves only and mark RSK-032 partially superseded by RSK-040. | ACCEPTED (MODIFIED) | Clarify in match_protocol (lines 429-431) that memory_schema_version applies strictly to save containers carrying memory envelopes (not memory-free PBEM delta bundles) and cross-reference schema_version on line 430; leave historical Section 4 row RSK-032 untouched (RSK-040 already records Supersedes RSK-032.). |

#### RSK-115: Stale Pre-`RSK-071` Cut Numbering in Section 4 `Summary Hazard` Text
* **Scope**: Section 4 (`RSK-037`, `RSK-067`)
* **What's Wrong**: Historical `Summary Hazard` descriptions cite `cut 3`, `cut 10`, and `Cuts 1-6` from before `fog_of_war` became Cut 3.
* **How to Fix**: Optionally add `[pre-RSK-071 cut numbering]` parenthetical notes for reader clarity.

#### RSK-116: Stale Cross-`Side` Visibility-Transfer Wording in `fog_of_war` Verification Invariant
* **Scope**: `fog_of_war` (line 295)
* **What's Wrong**: Line 295 still says `"a nation's visibility transfers cleanly to its new Side"`, contradicting `RSK-040` and `RSK-071` derived per-`Side` visibility.
* **How to Fix**: Reword line 295 so persistent visibility refreshes cleanly per `Side` from `WorldState` without orphaned or cross-`Side` leaked visibility.

#### RSK-117: Residual `"dry-run"` and Redundant Composition Wording (`wasm_bridge` & `llm_orchestrator`)
* **Scope**: `wasm_bridge` (line 458), `llm_orchestrator` (lines 149, 350)
* **What's Wrong**: Line 458 calls `validate_action` `"dry-run checks"` (pre-`RSK-066`), and lines 149/350 list `wasm_bridge, match_protocol, and standard_ai` rather than `wasm_bridge (bundling match_protocol and standard_ai)` as on line 354.
* **How to Fix**: Update line 458 to `"read-only validate_action checks"` and align lines 149/350 with line 354.

#### RSK-118: PBEM Header Set Clarity and `RSK-032` Supersession Cross-Reference
* **Scope**: `match_protocol` (lines 429–431), Section 4 (`RSK-032`)
* **What's Wrong**: Lines 429–431 blur save headers (`memory_schema_version`) with memory-free PBEM bundles and omit `schema_version` on line 430; `RSK-032` omits a note that `RSK-040` removed `MajorPowerSideSwitched`.
* **How to Fix**: Clarify `memory_schema_version` applies only to containers carrying memory envelopes, cross-reference `schema_version` on line 430, and annotate `RSK-032` with `(partially superseded by RSK-040)`.

---

## Clean Architectural Passes

* **sdd_egm_gb_sre (Upstream Pre-Dispatch Pruned — `module`-only Archetypes):** All 17 `CandidateCuts` declare `* **Archetype:** module` with zero `container_service` or `infra` daemons (`open-hex` executes locally via desktop WebGL2 browser served over `127.0.0.1` Node launcher, native/Node CLI, and portable PBEM files); cloud/server SRE concerns (SLO alerts, container orchestration, multi-region failover) are inapplicable in v1.
* **sdd_egm_gb_infrastructure (Upstream Pre-Dispatch Pruned — `module`-only Archetypes):** All 17 `CandidateCuts` declare `* **Archetype:** module` with zero cloud IaC, managed databases, VPCs, or hosted servers; local runtime filesystem/browser storage boundaries are covered under Packaging and Security.
* **sdd_egm_gb_subsystem_dag (Core DAG & CINV Symmetry):** Verified 100% acyclic 17-cut DAG with exact 40-edge parity between Section 3 Mermaid and Section 5 `Depends on:`, 17-row Workspace Table alignment, 100% symmetric `CINV-1`–`CINV-8` `Applies to:` / `Upholds:` mapping, clean `RSK-071` `sim_core`/`fog_of_war` split wiring, and clean `RSK-068` `turn_engine` forwarding.
* **sdd_egm_gb_security (Zero Blockers):** `CINV-2`, `CINV-3`, and `CINV-5` hold cleanly across the `RSK-071` Rust/TS split (`RSK-038` browser/Node `llm_orchestrator` split, `RSK-040` immutable `MajorPower` `Side`, `RSK-052` archive/path checks, `RSK-054` `redirect: 'manual'`, and `RSK-056` metadata allowlisting), with only two cut-level Majors (`RSK-082`, `RSK-091`) and Nits (`RSK-093`, `RSK-103`, `RSK-104`) remaining.
* **sdd_egm_gb_agentic_safety (`agent_prompts_and_memory` Isolation):** Verified `agent_prompts_and_memory` write-disjoint Stage 2a/2b schema partitioning, read-only Intelligence Office enforcement, and `CINV-7` dual-layer `IntelMemoryBank` / `StrategicMemoryBank` compaction bounds cleanly integrated.
