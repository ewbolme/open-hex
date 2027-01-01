---
sdd_cut_archetype: module
sdd_spec_id: SPEC-match_protocol
sdd_level: COMPONENT
sdd_implements: match_protocol
sdd_impl_status: NOT_STARTED
---

# Design Specification: `match_protocol`

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/match_protocol` is the pure-Rust, transport-agnostic match session, portable save-container, relay-ready play-by-email (`PBEM`) delta turn-bundle, hash-chain integrity, and read-only keyframed replay subsystem for `open-hex`. It sits immediately above `turn_engine` (`crates/turn_engine`) and exposes opaque binary/JSON envelopes, plain serializable header structs, and session handles exclusively to `wasm_bridge` (Cut 14), which serves `web_client` (Cut 16) and the `llm_orchestrator` CLI (`standard_ai` is decoupled). File-system and `IndexedDB` StorageAdapter I/O live strictly inside TypeScript `packages/`.

`match_protocol` owns no gameplay rules, Fog-of-War projection filters, AI planners, WebAssembly bindings, or disk/network I/O. It persists and verifies exact-match versioned artifacts referencing static scenarios solely by `sim_core::ScenarioBundleHash`, records explicit Stage 2 brackets and `EndTurn` steps using a crate-owned serializable step enum, and acts as the architectural sole minter of `fog_of_war::ReplayObserverSession` for pre-terminal replay viewing (`§2.2.6`, `RSK-134`).

### 1.2 Problem Statement

With `turn_engine` complete, `open-hex` executes deterministic multi-domain turns and in-memory replays, but lacks a durable, verifiable session protocol:

1. **Bounded portable saves:** No exact-match versioned container stores bounded `TurnStart` or sealed-terminal checkpoints, compressed action history, hash chains, sliding-window dispatches, and verified faction-scoped `MemoryEnvelope` records without bloating RAM or leaking `CINV-3` credentials (`§2.2.2`, `§2.3`, `§2.4`).
2. **Relay-ready `PBEM` deltas:** No single-turn bundle separates shareable turn actions from private faction state while supporting idempotent re-import and accidental-corruption / divergence detection among trusted peers (`§2.2.3`, `§2.2.4`).
3. **Safe live session boundary:** No transport-agnostic `MatchSession` isolates `TurnEngine`, enforces `TurnStart`/sealed-terminal checkpoint boundaries (eliminating mid-turn stage ambiguity without modifying `sim_core`), handles mid-turn victory and poisoned-session recovery, and validates inbound bundles atomically (`§2.2.5`).
4. **RAM-bounded replay observation:** No read-only `ReplaySession` caps `WorldDynamicState` keyframe RAM for WebAssembly while gating pre-terminal `fog_of_war::ReplayObserverSession` projection (`§2.2.6`, `RSK-134`).

### 1.3 Measurable Goals

| Goal ID | Measurable Objective |
| :--- | :--- |
| **G-1** | Deliver pure-Rust `crates/match_protocol` compiling cleanly on native Rust and `wasm32-unknown-unknown` with zero C `-sys` dependencies, zero `HashMap`/`HashSet`, zero floats, and zero TypeScript StorageAdapter I/O (`§2.1`). |
| **G-2** | Deliver framed `SaveContainer` encoding/decoding with `O(1)` uncompressed `SaveHeader` inspection, `body_sha256` verification, bounded checkpoints (`§2.3`), sliding-window staff dispatches, deflate-compressed UTF-8 JSON `SaveBody`, and verified `sim_core::MemoryEnvelope` slots (`§2.2.2`). |
| **G-3** | Deliver relay-ready single-turn delta `PbemTurnBundle` export/import carrying `match_id`, `turn_seq`, `idempotency_key`, and hash-chain links while excluding private state, enforcing idempotent duplicate checks, and failing closed with zero mutation (`§2.2.3`, `§2.2.5`). |
| **G-4** | Enforce exact v1 version equality across `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, and (strictly when `memory_envelope_count > 0` on save containers) `memory_schema_version`, strict `deny_unknown_fields`, and `CINV-3` credential/URL rejection (`§2.2.2`, `§2.4`). |
| **G-5** | Deliver `MatchSession` keeping `TurnEngine` private, recording `ProtocolReplayStep` (`BeginStage2`, `FinishStage2`, `ApplyAction`, `EndTurn`), handling mid-turn victory and clean-checkpoint recovery, maintaining hash chains, and importing `PBEM` bundles atomically (`§2.2.4`, `§2.2.5`). |
| **G-6** | Deliver strictly read-only `ReplaySession` with one unified `max_cache_bytes`-bounded LRU keyframe cache, action-only `turn_engine::replay_steps` jumping/stepping, cross-side replay inspection, and sole architectural minting of `fog_of_war::ReplayObserverSession` (`§2.2.6`). |
| **G-7** | Enforce a closed non-reflecting error taxonomy (`MatchProtocolError`, `MatchProtocolErrorCode`), preserve typed `fog_of_war` validation/engine errors on live methods, and expose a pure-Rust envelope/header/session API to `wasm_bridge` without modifying upstream crates or `PROTOCOL_ABI_VERSION` (`§2.1`, `§2.4`). |

### 1.4 References & Terminology

* **Traceability IDs:** `CINV-*` core invariants and `RSK-*` finding IDs resolve to `docs/openspec/architecture_brief.md`; `REV-*` design-review IDs resolve to `goldfish_review_report.md` and `architecture_brief.md` review annotations.
  * `CINV-1`: Bit-identical deterministic `sim_core::WorldStateHash` across native, `wasm32`, and action-only replay without invoking AI or tactical planners.
  * `CINV-2`: Strict Fog-of-War isolation; zero unspotted enemy ground truth, `action_seq`, hidden opponent stockpiles/plans, or opposing-faction LLM text exposed to live players or outbound `PBEM` bundles.
  * `CINV-3`: Zero credentials, API keys, tokens, or `baseUrl` values persisted or reflected in saves, `PBEM` bundles, provenance records, or errors.
  * `CINV-4`: Zero-mutation fail-closed rejection of invalid, mismatched, corrupted, or unknown-field inputs, and forward-only committed execution.
  * `CINV-7`: Strict faction scoping, deterministic bounded memory retention, and accurate context handoff across turns via `MemoryEnvelope` persistence.
* **Acronyms:** `PBEM` (play-by-email).
* **Upstream Constants (frozen, exact-match in v1):** `scenario_schema::SCHEMA_VERSION` (`"1.0"`), `scenario_schema::RULESET_VERSION` (`"1.0"`), `scenario_schema::CANONICAL_HASH_VERSION` (`"1.0"`), `sim_core::MEMORY_SCHEMA_VERSION` (`"1.0"`), `sim_core::MAX_MEMORY_PAYLOAD_BYTES` (`4_194_304` bytes), and `match_protocol::PROTOCOL_VERSION` (`"1.0"`).
* **Upstream Crate Boundaries:** Direct production dependencies are `sim_core`, `fog_of_war`, and `turn_engine` (dev-only: `scenario_schema`); the sole direct workspace consumer is `wasm_bridge` (`web_client` and the `llm_orchestrator` CLI consume `match_protocol` through `wasm_bridge`, and `standard_ai` is decoupled).

---

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    caller["Direct Consumer: wasm_bridge (serves web_client & llm_orchestrator CLI; StorageAdapter in packages/)"]
    session["MatchSession (Private TurnEngine, Checkpoints, Chain, PBEM)"]
    replay["ReplaySession (Read-Only, Unified LRU Cache, ReplayObserverSession)"]
    codec["Framed Envelopes: SaveContainer (OHSV) & PbemTurnBundle (JSON/Bytes)"]
    engine["turn_engine::TurnEngine & replay_steps"]
    fow["fog_of_war::ReplayObserverSession & SimulationEngine"]
    core["sim_core (WorldDynamicState, MemoryEnvelope, WorldStateHash)"]

    caller --> session
    caller --> replay
    caller --> codec
    session --> codec
    session --> engine
    replay --> codec
    replay --> engine
    replay --> fow
    engine --> fow
    fow --> core
    codec --> core
```

**Crate Placement & Dependencies (Authoritative):**
* Workspace crate path: `crates/match_protocol` (registered in root `Cargo.toml` `members` and `default-members`).
* Production dependencies (pinned to workspace `Cargo.toml`): `sim_core` (workspace), `fog_of_war` (workspace), `turn_engine` (workspace), `serde = "1.0.229"` (`features = ["derive"]`), `serde_json = "1.0.154"`, `flate2 = "1.1.11"` (`default-features = false`, `features = ["miniz_oxide"]` — pure-Rust zero-C-`-sys` compression for `wasm32` per `RSK-085`), `sha2 = "0.11.1"`, `thiserror = "2.0.21"`. Zero WebAssembly bindings, zero codegen features (`schemars`/`ts-rs`), zero `HashMap`/`HashSet`, zero floating-point math, zero filesystem/network/clock imports, and zero edits to existing frozen upstream crates or `packages/**` (`RSK-037`, `RSK-123`).
* Development-only dependencies: `scenario_schema` (workspace), `wasm-bindgen = "=0.2.130"`, and `wasm-bindgen-test = "0.3.80"` (under `wasm32-unknown-unknown` dev-dependencies).
* **`wasm_bridge` Surface Constraint (`RSK-125`):** Public API exports strictly opaque encoded byte/JSON envelopes, plain `serde` header structs, Data Transfer Object (`DTO`) metadata structs, `MatchSession`, and `ReplaySession` (zero exposed `TurnEngine` or raw mutable `WorldState` handles). `wasm_bridge` (Cut 14) owns any `#[wasm_bindgen]` wrapper exports over `match_protocol`'s plain pure-Rust `serde` header structs (`RSK-125`).

### 2.2 Public Interface & Data Models

#### 2.2.1 Version Constants & Structural Bounds

| Constant | Value | Purpose |
| :--- | :--- | :--- |
| `PROTOCOL_VERSION` | `"1.0"` | Exact v1 protocol version required on save containers and `PBEM` turn bundles (`RSK-077`). |
| `SAVE_CONTAINER_MAGIC` | `"OHSV"` (4 ASCII bytes) | Magic prefix identifying framed portable save containers. |
| `SAVE_FORMAT_VERSION` | `1` (`u8`) | Binary framing version byte preceding header length. |
| `MAX_RETAINED_CHECKPOINTS` | `16` | Hard cap on checkpoints stored in `SaveBody` (`§2.3`; `RSK-056`). |
| `MAX_RETAINED_STAFF_DISPATCHES` | `256` | Sliding-window cap on retained staff dispatch records inside `SaveBody` (`RSK-021`, `RSK-056`). |
| `MAX_DISPATCH_TEXT_BYTES` | `2_048` | Per-record UTF-8 byte cap on `StaffDispatchRecord::summary_text`. |
| `MAX_MATCH_ID_BYTES` | `128` | Max length of `match_id` (`^[A-Za-z0-9._-]{1,128}$`). |
| `MAX_IDEMPOTENCY_KEY_BYTES` | `128` | Max length of `idempotency_key` (`^[A-Za-z0-9._:/-]{1,128}$`). |
| `MAX_PROVIDER_OR_MODEL_ID_BYTES` | `128` | Per-field UTF-8 byte cap on `DispatchProvenance::provider_id` and `model_id`. |
| `MAX_FALLBACK_CAUSE_BYTES` | `64` | Per-record UTF-8 byte cap on `DispatchProvenance::fallback_cause`. |
| `DEFAULT_REPLAY_CACHE_BYTES` | `16_777_216` (`16 MiB`) | Default WebAssembly RAM byte ceiling for `ReplaySession`'s unified LRU keyframe cache (`RSK-083`). |
| `MAX_SAVE_HEADER_BYTES` | `65_536` (`64 KiB`) | Pre-allocation ceiling on the uncompressed JSON `SaveHeader` frame. |
| `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` | `268_435_456` (`256 MiB`) | Operational decode ceiling (`Take` limit = `+ 1` byte) preventing runaway OOM on malformed DEFLATE streams (`§2.2.2`; adversarial ratio save-bomb defense remains rejected per `RSK-103`). |

#### 2.2.2 Wire Types & Framed Portable Save Container (`SaveContainer`)

**Canonical Wire Conventions:**
* **Canonical JSON:** Compact `serde_json::to_vec` (zero pretty-printing whitespace) over structs in declaration order and `BTreeMap` key order (no `HashMap` or `preserve_order`).
* **`DigestHex`:** Lowercase 64-character hex string matching `^[0-9a-f]{64}$`.
* **`match_seed` (wire):** 16-character lowercase hex string matching `^[0-9a-f]{16}$` (wire-identical to `tactical_executor::MatchSeedHex`, with lossless conversion to/from `u64`), avoiding JavaScript 53-bit precision loss across `wasm_bridge`.
* **`ProtocolReplayStep`:** Crate-owned strict `serde` wire enum (because frozen `turn_engine::ReplayStep` lacks `serde` derives) using pinned `kind`-tagged JSON objects with `#[serde(deny_unknown_fields)]` and empty-object struct payloads on zero-argument variants (avoiding `serde#2294` unit-variant failures), with lossless `From`/`Into` conversions to/from `turn_engine::ReplayStep`:
  * `BeginStage2 {}` (`"kind": "begin_stage2"`)
  * `FinishStage2 {}` (`"kind": "finish_stage2"`)
  * `ApplyAction { action: sim_core::TurnAction }` (`"kind": "apply_action"`)
  * `EndTurn {}` (`"kind": "end_turn"`)

**Binary Frame & Codec (`SaveContainer`):** `SAVE_CONTAINER_MAGIC` (`4` bytes) + `SAVE_FORMAT_VERSION` (`1` byte) + `header_len_le` (`4` bytes little-endian `u32`, `<= MAX_SAVE_HEADER_BYTES`) + uncompressed UTF-8 JSON `SaveHeader` + raw RFC 1951 DEFLATE-compressed UTF-8 JSON `SaveBody` via `flate2::write::DeflateEncoder` / `flate2::read::DeflateDecoder` at fixed `Compression::new(6)` (`GzEncoder` and `ZlibEncoder` are explicitly banned). Decode checks follow `§2.4` precedence: minimum framing (`>= 9` bytes), `header_len <= MAX_SAVE_HEADER_BYTES`, bounds-checked slicing, `body_sha256` over raw compressed body bytes before decompression, `Take` limit `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1`, and `decoder.total_in() == compressed_body.len() as u64` (zero trailing unconsumed bytes). Scenarios are referenced solely by `sim_core::ScenarioBundleHash`, never embedded (`REV-075`).

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`SaveHeader`** | Uncompressed `O(1)`-inspectable metadata (`#[serde(deny_unknown_fields)]`): `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version` (exact-match `String` per `§1.4`), `memory_schema_version: Option<String>` (strictly `None` iff `memory_envelope_count == 0`, strictly `Some(sim_core::MEMORY_SCHEMA_VERSION)` iff `memory_envelope_count > 0`), `scenario_bundle_hash: sim_core::ScenarioBundleHash`, `match_id: String` (`^[A-Za-z0-9._-]{1,128}$`), `match_seed: String` (`^[0-9a-f]{16}$`), `turn_seq: u32` (count of sealed power turns, `0` before first seal), `idempotency_key: Option<String>` (strictly `None` iff `turn_seq == 0`, strictly `Some(turn_records.last().idempotency_key)` iff `turn_seq >= 1`; `^[A-Za-z0-9._:/-]{1,128}$`), `initial_state_hash: WorldStateHash`, `latest_state_hash: WorldStateHash`, `latest_chain_hash: DigestHex`, `body_sha256: DigestHex` (SHA-256 of raw compressed `SaveBody` bytes), `retained_checkpoint_count: u32`, `retained_dispatch_count: u32`, `memory_envelope_count: u32`, `victor: Option<PlayableSide>` (sourced from `TurnEngine::victor()`). |
| **`SaveBody`** | Compressed payload (`#[serde(deny_unknown_fields)]`): `turn_records: Vec<CommittedTurnRecord>` (contiguous 1-based `1..=header.turn_seq`), `checkpoints: Vec<RetainedCheckpoint>` (`1..=16`, strictly ascending `turn_seq`, containing `0` and `header.turn_seq`), `staff_dispatches: Vec<StaffDispatchRecord>` (`<= 256`, strictly ascending `sequence`), `memory_envelopes: Vec<sim_core::MemoryEnvelope>` (uniquely keyed and canonically sorted by `(major_power_id, bank_kind)`). |
| **`CommittedTurnRecord`** | One sealed power turn: `turn_seq: u32`, `campaign_turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `idempotency_key: String`, `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: DigestHex`, `chain_hash: DigestHex`, `steps: Vec<ProtocolReplayStep>` (non-empty, zero interior `EndTurn`; final step is `EndTurn` unless replaying yields `victor().is_some()` strictly on the final step, in which case trailing `EndTurn` may be omitted). |
| **`RetainedCheckpoint`** | Bounded snapshot captured at a `TurnStart` or sealed-terminal boundary (`turn_seq: u32`, `state_hash: WorldStateHash`, `dynamic_state: sim_core::WorldDynamicState`), retained per `§2.3`. Every checkpoint is validated on load via `WorldState::from_checkpoint` (`compute_hash() == state_hash == expected_hash`, matching `match_seed`, zero stale transient combat support). |
| **`StaffDispatchRecord`** | Sliding-window non-secret dispatch & provenance entry (`sequence: u32`, `turn_seq: u32`, `campaign_turn: u32`, `side_id: SideId`, `major_power_id: MajorPowerId`, `role_id: sim_core::RoleId`, `stage_id: sim_core::StageId`, `summary_text: String` `<= 2_048 B`, `provenance: DispatchProvenance`). `sequence` is strictly monotonic ascending; exceeding `MAX_RETAINED_STAFF_DISPATCHES` (`256`) evicts the oldest/lowest-`sequence` entry (FIFO). Full-log export inside save containers is prohibited (`RSK-021`, `RSK-056`). |
| **`DispatchProvenance`** | Non-secret execution metadata aligned with Cut 7 `RoleDispatchRecord`: `provider_id: String` (`<= 128 B`), `model_id: String` (`<= 128 B`), `prompt_static_hash: DigestHex`, `schema_hash: DigestHex`, `input_tokens: u32`, `output_tokens: u32`, `cached_input_tokens: u32`, `attempts: u32`, `fallback_used: bool`, `fallback_cause: Option<String>` (`<= 64 B`). Audited by `§2.4` `CINV-3` scanning. |
| **`memory_envelopes` (`Vec<sim_core::MemoryEnvelope>`)** | Stored directly without an outer double-wrapper (`RSK-084`), uniquely keyed and canonically sorted by `(major_power_id, bank_kind)`. Each envelope's `payload_utf8` is bounded by `sim_core::MAX_MEMORY_PAYLOAD_BYTES` (`§1.4`) and verified via `sim_core::MemoryEnvelope::from_verified_json` / `verify()` + `verify_for_world(world, &major_power_id, bank_kind)` plus `§2.4` `CINV-3` raw-key and `payload_utf8` scanning. `SaveHeader::body_sha256` (raw compressed `SaveBody` bytes) paired with `MemoryEnvelope::payload_digest` (raw `payload_utf8` bytes) satisfies `RSK-049`/`RSK-077` raw-byte digest verification before typed inner-bank deserialization without double wrapping. |

#### 2.2.3 Relay-Ready Delta `PBEM` Turn Bundle (`PbemTurnBundle`)

A `PbemTurnBundle` carries strictly one sealed power turn's action delta and hash-chain link for trusted-peer turn exchange (`RSK-002`, `RSK-015`, `RSK-021`, `RSK-133`), encoded as strict UTF-8 JSON (`#[serde(deny_unknown_fields)]`):

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`PbemTurnBundleHeader`** | `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version` (exact match per `§1.4`; **strictly NO `memory_schema_version`**), `scenario_bundle_hash: sim_core::ScenarioBundleHash`, `match_id: String`, `turn_seq: u32` (1-based sealed turn index), `campaign_turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `idempotency_key: String`, `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: DigestHex`, `chain_hash: DigestHex`. |
| **`PbemTurnBundle`** | `{ header: PbemTurnBundleHeader, steps: Vec<ProtocolReplayStep> }`. Follows the same single-trailing-`EndTurn` / terminal-victory step rule as `CommittedTurnRecord` and excludes all staff dispatches, agent memories, provenance records, checkpoints, and credential/URL fields (`CINV-2`, `CINV-3`). |

*(Trusted-peer scope and Ed25519 deferral are defined in `§2.7` and `§3.3`.)*

#### 2.2.4 Hash-Chain Definition

All hash-chain preimages use `u32_be` length-prefixed binary `SHA-256` framing matching `sim_core::hash`, returning lowercase 64-char hex `DigestHex`:

* **Domain Tag:** `"open-hex:match-protocol:chain:v1"`
* **Genesis (`turn_seq == 0`):** length-prefixed sequence of `[domain_tag, "genesis", scenario_bundle_hash, match_id, match_seed (16-char lowercase hex), initial_state_hash]`.
* **Per-turn link (`turn_seq >= 1`):** length-prefixed sequence of `[domain_tag, "turn", prev_chain_hash, turn_seq (u32_be), campaign_turn (u32_be), active_side (canonical string), active_power (canonical string), idempotency_key, prev_state_hash, post_state_hash, canonical_steps_json_bytes]` where `canonical_steps_json_bytes` is compact canonical JSON (`§2.2.2`) of `Vec<ProtocolReplayStep>`.

Binding `campaign_turn`, `active_side`, and `active_power` alongside `prev_chain_hash`, hashes, `idempotency_key`, and steps prevents collision or metadata drift without relying on string delimiters.

#### 2.2.5 Transport-Agnostic `MatchSession` API

`MatchSession` owns a strictly private `turn_engine::TurnEngine`, `match_id`, `match_seed` (`u64` internally; 16-char lowercase hex on wire), `current_turn_seq: u32`, `initial_state_hash`, `latest_chain_hash`, committed `turn_records`, open current-turn `pending_steps` (cleared on every committed seal or recovery), `checkpoints` (bounded `TurnStart` and sealed-terminal snapshots), `staff_dispatches` (sliding window), and `memory_envelopes` (`BTreeMap<(MajorPowerId, MemoryBankKind), sim_core::MemoryEnvelope>`).

* **No raw engine exposure:** `TurnEngine` is strictly private (no `engine()` or `engine_mut()`). `MatchSession` exposes `CINV-2`-safe read forwarders: `turn`, `active_side`, `active_side_id`, `active_power`, `victor`, `stage`, `state_hash`, `is_poisoned`, `victory_points`, `role_topology`, `fow_view`, `active_fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, terminal-gated `observer_view` / `observer_render_slice`, `turn_event_log`, `combat_reports`, and `validate_action`.
* **Typed error preservation:** Live action and validation wrappers (`validate_action`, `begin_stage2`, `finish_stage2`, `apply_action`, plus the recording adapter below) preserve typed `fog_of_war::ValidationError` / `FowError` / `ApplyActionError` semantics so `CINV-4` own-side `ValidationErrorCode`s are never flattened into `MatchProtocolErrorCode::EngineError`.
* **Post-victory mutation lock:** Once `victor().is_some()` and `pending_steps.is_empty()` (turn sealed), mutating calls (`begin_stage2`, `finish_stage2`, `apply_action`, `end_turn`, `seal_terminal_turn`, `import_turn_bundle`) reject without mutating state.
* **`state_revision` reset note:** Rebuilding `TurnEngine::from_world_unmodified` on `from_save_bytes`, `import_turn_bundle` (`Applied`), and `recover_last_clean_turn` resets `fog_of_war::FowTracker`'s per-side `state_revision` back to `1`; downstream consumers (`wasm_bridge` / `map_renderer`) must invalidate cached chunk revisions after those calls.

| Entry Point | Contract / Behavior |
| :--- | :--- |
| `MatchSession::new` | Validates `match_id` grammar/caps + `CINV-3`, initializes `TurnEngine::from_static_scenario`, computes `initial_state_hash` and genesis `chain_hash`, sets `current_turn_seq = 0`, and stores Turn-0 `TurnStart` checkpoint. |
| `MatchSession::from_save_bytes` | Runs `§2.4` `SaveContainer` decode precedence in full (framing, raw-JSON credential/version checks, `body_sha256`, bounded DEFLATE + `total_in`, `SaveHeader`-vs-`SaveBody` cross-checks, every checkpoint via `WorldState::from_checkpoint`, contiguous `turn_records` & `chain_hash`, `memory_envelopes` `from_verified_json`/`verify_for_world` + `payload_utf8` scan, `staff_dispatches` checks), rebuilds `TurnEngine::from_world_unmodified` from the latest checkpoint (requiring `stage() == TurnStart || victor().is_some()`), and resets `FowTracker` `state_revision` to `1`. |
| `MatchSession::inspect_save_header` | `O(1)` uncompressed header inspection executing `§2.4` decode steps 1–4 without decompressing `SaveBody`. |
| `MatchSession::to_save_bytes` | Requires `!is_poisoned()`, `pending_steps.is_empty()`, and `(stage() == TurnStart || victor().is_some())`, then encodes `SaveContainer` (`§2.2.2`). |
| `MatchSession::recording_engine_mut` | Returns a scoped `fog_of_war::SimulationEngine` adapter wrapping the private engine that appends `begin_stage2`, `finish_stage2`, and `apply_action` to `pending_steps` strictly on `Ok(...)` (preserving typed errors) and rejects unkeyed `end_turn()`. |
| `MatchSession::begin_stage2` / `finish_stage2` / `apply_action` | Forwards to the private engine; rejects when poisoned or after sealed victory; appends the corresponding `ProtocolReplayStep` to `pending_steps` strictly on `Ok(...)` (preserving typed `ValidationError`/`FowError`/`ApplyActionError`). |
| `MatchSession::end_turn` | Pre-mutation barrier checks `!is_poisoned()`, `victor().is_none()`, `idempotency_key` grammar + `CINV-3`, and `current_turn_seq.checked_add(1)`. Snapshots `campaign_turn`, `active_side: PlayableSide` (because `EndTurnResult` returns `SideId`), `active_power`, and `TurnStart` `prev_state_hash` *before* calling `TurnEngine::end_turn()`. On `Ok`, appends `ProtocolReplayStep::EndTurn`, seals `CommittedTurnRecord`, computes `chain_hash`, increments `current_turn_seq`, clears `pending_steps`, appends and prunes `TurnStart` checkpoint (`§2.3`), and returns `(EndTurnResult, PbemTurnBundle)`. On error without poison, `pending_steps` and committed state remain untouched. |
| `MatchSession::seal_terminal_turn` | For mid-turn victory only (`!is_poisoned()`, `victor().is_some()`, `!pending_steps.is_empty()`, valid `idempotency_key`, checked `current_turn_seq + 1`). Seals final `CommittedTurnRecord` and `PbemTurnBundle` directly from `pending_steps` and current `state_hash()` without calling `TurnEngine::end_turn()` and without appending trailing `EndTurn`, advances `current_turn_seq`, clears `pending_steps`, captures and prunes the sealed-terminal checkpoint (`§2.3`), and unlocks post-victory read/save/export APIs. |
| `MatchSession::recover_last_clean_turn` | Restores a fresh unpoisoned `TurnEngine::from_world_unmodified` from the latest verified checkpoint in `self.checkpoints`, clears `pending_steps`, preserves committed `turn_records`, `staff_dispatches`, and `memory_envelopes`, and resets `FowTracker` `state_revision` to `1`. |
| `MatchSession::export_turn_bundle` | Returns the sealed delta `PbemTurnBundle` for `turn_seq` (`UnknownTurn` if absent). |
| `MatchSession::encode_turn_bundle_json` / `decode_turn_bundle_json` | Strict canonical JSON encoding/decoding following `§2.4` credential/version precedence (`deny_unknown_fields`, no `memory_schema_version`). |
| `MatchSession::import_turn_bundle` | Preconditions: `!is_poisoned()`, `stage() == TurnStart`, and `victor().is_none()`. Follows `§2.4` precedence: checks exact versions, `scenario_bundle_hash`, `match_id`, `idempotency_key` + `CINV-3`, non-empty `steps` with zero interior `EndTurn`, and recomputes `chain_hash` over `bundle.header` + `bundle.steps` *before* idempotency and replay. Rejects `turn_seq == 0` and checked-overflow `current_turn_seq + 1`. **Idempotency:** for `turn_seq <= current_turn_seq`, requires matching `idempotency_key`, `prev_chain_hash`, `chain_hash`, `prev_state_hash`, `post_state_hash`, and exact `bundle.steps == committed.steps` to return `ImportBundleOutcome::AlreadyApplied` (else `IdempotencyConflict`). **Next turn:** requires `pending_steps.is_empty()`, `prev_chain_hash == latest_chain_hash`, `prev_state_hash == latest_state_hash`, and replays `steps` against a clean clone of the latest checkpoint via `turn_engine::replay_steps`; omitting trailing `EndTurn` is accepted strictly when replaying yields `victor().is_some()` on the final step (no post-victory trailing steps). On full match, swaps in the rebuilt engine (`state_revision` reset to `1`), sealed record, `current_turn_seq`, `latest_chain_hash`, and pruned checkpoint (`§2.3`), preserving local `staff_dispatches` and `memory_envelopes`. Any error leaves `MatchSession` byte-identical. |
| `MatchSession::record_staff_dispatch` | Rejects if poisoned; validates `major_power_id` exists in scenario, `side_id` matches immutable `SideId`, `turn_seq <= current_turn_seq`, strictly ascending `sequence: u32`, `role_id`/`stage_id`, metadata byte caps, and `CINV-3`; appends and evicts oldest/lowest-`sequence` entry when length exceeds `MAX_RETAINED_STAFF_DISPATCHES` (`256`). |
| `MatchSession::set_memory_envelope` / `memory_envelope` | Write rejects if poisoned; validates via `from_verified_json` / `verify()` + `verify_for_world(world, &major_power_id, bank_kind)` plus `CINV-3` raw-key and `payload_utf8` scanning before inserting under `(major_power_id, bank_kind)`. Single-side read follows `§2.7`. |
| `MatchSession::staff_dispatches_for_side` | Filters strictly to caller-supplied `side_id` under `§2.7` host authorization boundary (`CINV-2`). |
| `MatchSession::all_staff_dispatches` / `all_memory_envelopes` | Post-victory cross-side read accessors strictly gated behind `victor().is_some()` (failing closed with `InvalidBoundary` while `victor().is_none()`). |

#### 2.2.6 Read-Only Keyframed `ReplaySession` API (`RSK-021`, `RSK-034`, `RSK-083`, `RSK-134`)

`ReplaySession` holds immutable `Arc<StaticScenario>`, `match_id`, `match_seed`, `initial_state_hash`, verified `turn_records`, retained validated `staff_dispatches` and `memory_envelopes`, **one unified** `max_cache_bytes: u64` LRU cache of `WorldDynamicState` keyframes keyed by `turn_seq: u32` (default `DEFAULT_REPLAY_CACHE_BYTES = 16 MiB`; baseline checkpoints from saves and Turn 0 alike reside strictly inside this cache — zero unbounded pinned seed vector), `current_turn_seq: u32` (initialized to `0`), and an owned `fog_of_war::ReplayObserverSession`.

* **Constructors:** `ReplaySession::from_save_bytes(scenario, save_bytes, max_cache_bytes)` (validating identically to `MatchSession::from_save_bytes`, populating cached baseline keyframes up to `max_cache_bytes`, and initializing cursor at `0` via `fog_of_war::ReplayObserverSession::from_replay_snapshot`) and `victor().is_some()`-gated `ReplaySession::from_completed_session(session, max_cache_bytes)` (failing closed with `InvalidBoundary` while `victor().is_none()`).
* **No mutation APIs:** Zero `apply_action`, `end_turn`, or `&mut WorldState` methods.
* **Sole `ReplayObserverSession` Minting (`RSK-134`):** `ReplaySession` is the architectural/review-enforced sole caller of `fog_of_war::ReplayObserverSession::from_replay_snapshot` / `load_replay_snapshot` across `wasm_bridge` and hosts (note: Rust module privacy cannot restrict downstream callers of an upstream public type).
* **Action-Only Deterministic Jumping (`jump_to_turn(turn_seq)`):**
  1. Validates `turn_seq <= latest_turn_seq` (else `ReplayTurnOutOfRange`, with zero cursor or observer mutation).
  2. Selects the highest cached LRU keyframe with `key_turn_seq <= turn_seq`; on miss below all cached entries (or oversized genesis), regenerates Turn 0 deterministically from `StaticScenario` + `match_seed` via `TurnEngine::from_static_scenario` — preventing eviction livelock if genesis alone exceeds `max_cache_bytes`.
  3. Replays `turn_records[key_turn_seq..turn_seq]` strictly via `turn_engine::replay_steps`, asserting every intermediate `post_state_hash` (`StateHashMismatch` on divergence, zero cursor/observer mutation). Never invokes `standard_ai`, `tactical_executor`, or `llm_orchestrator`.
  4. Measures reconstructed `WorldDynamicState` canonical JSON size via a zero-allocation `std::io::Write` byte-counting sink (no throwaway JSON buffer allocation). Inserts into the unified LRU cache and evicts least-recently-used entries (including Turn 0 if needed) strictly while `cached_bytes > max_cache_bytes`; if a single entry alone exceeds `max_cache_bytes`, returns it without caching.
  5. Swaps the snapshot into the owned `fog_of_war::ReplayObserverSession` via `load_replay_snapshot` (preserving prior cursor and snapshot on error).
* **Stepping, Stats & Read-Only Accessors:**
  * `step_forward()` / `step_backward()` delegate to `jump_to_turn`; stepping past `latest_turn_seq` or below `0` returns `ReplayTurnOutOfRange` with zero cursor or observer mutation.
  * `cache_stats()` returns `ReplayCacheStats` with checked `u64`/`u32` fields (`entries: u32`, `cached_bytes: u64`, `max_cache_bytes: u64`, `hits: u64`, `misses: u64`).
  * Metadata forwarders: `match_id()`, `match_seed()`, `turn()`, `active_side()`, `active_power()`, `victor()`, `role_topology()`, `current_turn_seq()`, `total_turns()`, `state_hash()`.
  * Cross-side replay inspection: `staff_dispatches()`, `staff_dispatches_for_side(side_id)`, `memory_envelopes()`, `memory_envelope(major_power_id, bank_kind)`.
  * Projections: `observer_view()`, `observer_render_slice(viewport)`, `fow_view(side)`, `render_slice(side, viewport)`.

### 2.3 Checkpoint Retention Policy (Authoritative)

Always retain `turn_seq == 0` (genesis) and the latest `turn_seq`, in strictly ascending order. While `checkpoints.len() > MAX_RETAINED_CHECKPOINTS` (`16`), evict the single interior index `i` (`1..checkpoints.len() - 1`) minimizing `checkpoints[i + 1].turn_seq - checkpoints[i - 1].turn_seq`; break ties by evicting the smallest `checkpoints[i].turn_seq`. This closed-form deterministic rule keeps checkpoint count `<= 16`, yields identical save digests across platforms, and preserves sparse coverage across 750-turn campaigns (`§4.3.1`).

### 2.4 Error Taxonomy, `CINV-3` Scanner & Validation Precedence

All `MatchProtocolError` values are closed and strictly non-reflecting (static user-safe `&'static str` templates; never embed untrusted identifiers, payloads, or credentials). Typed `fog_of_war` errors pass through on live `MatchSession` action/validation methods (`§2.2.5`).

| Type | Variants / Fields | Meaning |
| :--- | :--- | :--- |
| `MatchProtocolErrorCode` | `InvalidFormat`, `IncompatibleVersion`, `ScenarioMismatch`, `MatchMismatch`, `HashChainCorrupted`, `StateHashMismatch`, `MemoryDigestMismatch`, `CredentialRejected`, `UnknownTurn`, `ReplayTurnOutOfRange`, `IdempotencyConflict`, `InvalidBoundary`, `SessionPoisoned`, `SerializationError`, `CompressionError`, `EngineError`, `IntegerOverflow` | Closed 17-variant taxonomy covering framing, exact-match version checks, integrity/digest mismatches, `CINV-3` rejections, cursor/boundary/poison guards, idempotency conflicts, codec/engine failures, and overflow. |
| `MatchProtocolError` | `{ code: MatchProtocolErrorCode, message: &'static str }` | Public error returned across fallible `match_protocol` framing, persistence, replay, and metadata APIs. |

**`CINV-3` Credential/URL Scanner (Authoritative):** Runs across `match_id`, `idempotency_key`, `StaffDispatchRecord`, `DispatchProvenance`, raw header/body/bundle JSON, and `sim_core::MemoryEnvelope::payload_utf8` (running the raw-JSON key pass as well when `payload_utf8` parses as JSON) on both writes and loads.
* **Raw-JSON object-key pass (before typed `deny_unknown_fields` deserialization):** Exact normalized (ASCII-lowercase) key match rejects `api_key`, `api-key`, `apikey`, `authorization`, `proxy_auth`, `bearer`, `password`, `passwd`, `secret`, `access_token`, `refresh_token`, `auth_token`, `client_secret`, `private_key`, `base_url`, `endpoint_url`, `proxy_url`, and `extra_headers` with `CredentialRejected` (never substring-matching allowlisted `input_tokens`, `output_tokens`, or `cached_input_tokens`).
* **String-value pass:** Rejects URL schemes (`http://`, `https://`, `ws://`, `wss://`), `userinfo@` URL authorities, query secrets (`?key=`, `?token=`, `&key=`, `&token=`), case-insensitive auth header/assignment prefixes (`bearer `, `authorization:`, `x-api-key`, `x-goog-api-key`), and boundary-anchored API-key prefixes (`sk-`, `AIza`, `ghp_` preceded by start-of-string or a non-alphanumeric delimiter), so benign WWII prose (`"task-force"`, `"Kursk-Orel"`, `"authorized"`, `"secret orders"`, `"token resistance"`) passes cleanly.

**Ordered Error Precedence:**
* **`SaveContainer` decode** (`inspect_save_header` runs steps 1–4): (1) minimum framing (`>= 9 B`), magic, format byte, `header_len <= MAX_SAVE_HEADER_BYTES`, slice bounds (`InvalidFormat`); (2) raw-JSON header key scan (`CredentialRejected`); (3) raw-JSON header version fields including `memory_schema_version` iff `memory_envelope_count > 0` before `deny_unknown_fields` (`IncompatibleVersion`); (4) strict `SaveHeader` parse (`SerializationError`), identifier/hex grammars (`InvalidFormat`), and string-value scan (`CredentialRejected`); (5) `body_sha256` over raw compressed body (`HashChainCorrupted`); (6) raw DEFLATE decode with `Take` cap `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` and `total_in == compressed_body.len()` (`CompressionError`); (7) raw-JSON body key scan (`CredentialRejected`); (8) strict `SaveBody` parse (`SerializationError`); (9) `scenario_bundle_hash` (`ScenarioMismatch`) and `SaveHeader`-vs-`SaveBody` cross-checks (`InvalidFormat` / `IncompatibleVersion`); (10) all retained checkpoints via `WorldState::from_checkpoint`, seed, hash, transient-support check (`StateHashMismatch` / `InvalidFormat`); (11) contiguous `turn_records`, single-trailing-`EndTurn` / terminal-victory rule, `chain_hash`, and replay metadata (`HashChainCorrupted` / `StateHashMismatch` / `InvalidBoundary`); (12) `memory_envelopes` canonical sort/uniqueness, `from_verified_json`/`verify()`/`verify_for_world()` (`MemoryDigestMismatch` / `IncompatibleVersion` / `InvalidBoundary`), and `payload_utf8` scan (`CredentialRejected`); (13) `staff_dispatches` bounds, monotonic `sequence`, ownership, `turn_seq`, caps, and scan (`CredentialRejected` / `InvalidBoundary`).
* **`import_turn_bundle`:** (1) `!is_poisoned()` (`SessionPoisoned`), `stage() == TurnStart` and `victor().is_none()` (`InvalidBoundary`); (2) when decoding JSON, raw-JSON key scan (`CredentialRejected`) -> raw-JSON version fields (`IncompatibleVersion`) -> strict parse (`SerializationError`); (3) exact versions (`IncompatibleVersion`), `scenario_bundle_hash` (`ScenarioMismatch`), `match_id` (`MatchMismatch`), `idempotency_key` grammar & scan (`CredentialRejected` / `InvalidFormat`); (4) non-empty `steps` with zero interior `EndTurn` (`InvalidBoundary`); (5) recompute `chain_hash` over `header` + `steps` *before* idempotency and replay (`HashChainCorrupted`); (6) `turn_seq == 0` (`InvalidBoundary`), duplicate `turn_seq <= current_turn_seq` matching all header fields + exact `steps` (`AlreadyApplied`, else `IdempotencyConflict`), `current_turn_seq.checked_add(1)` overflow (`IntegerOverflow`), out-of-sequence `turn_seq > current_turn_seq + 1` (`InvalidBoundary`); (7) `pending_steps.is_empty()` (`InvalidBoundary`), `prev_chain_hash` (`HashChainCorrupted`), `prev_state_hash` (`StateHashMismatch`); (8) clean-checkpoint `replay_steps` (`EngineError` / `InvalidBoundary` on bad terminal-victory omission or post-victory trailing steps) and `final_state_hash` (`StateHashMismatch`).

### 2.5 System Invariants

| Invariant ID | Rule & Authoritative Reference |
| :--- | :--- |
| **INV-1** | **Deterministic Action-Only Replay & Cross-Target Parity (`CINV-1`):** `SaveContainer`, `PbemTurnBundle`, `u32_be`-framed hash chains (`§2.2.4`), `ReplaySession`, and unified LRU byte accounting (`§2.2.6`) reproduce bit-identical `WorldStateHash` and `chain_hash` across native and `wasm32` without invoking AI or tactical planners. |
| **INV-2** | **Strict Faction Scoping & Replay-Only Pre-Terminal Observer (`CINV-2`):** `MatchSession` keeps `TurnEngine` private (`§2.2.5`); outbound `PbemTurnBundle`s exclude all private faction state (`§2.2.3`); live cross-side dispatch/memory/observer accessors fail closed until `victor().is_some()`; `ReplayObserverSession` pre-terminal viewing is restricted architecturally to `ReplaySession` (`§2.2.6`). |
| **INV-3** | **Zero Credentials or Endpoint URLs (`CINV-3`):** Saves, `PBEM` bundles, dispatches, provenance, `MemoryEnvelope::payload_utf8`, and non-reflecting errors satisfy the raw-key + string-value scanner and byte caps in `§2.4` and `§2.2.1`. |
| **INV-4** | **Exact Version Equality, Strict Parsing & Zero-Mutation Failure (`CINV-4`):** Every wire struct enforces `deny_unknown_fields` and exact v1 version equality (`memory_schema_version: Option<String>` strictly `Some("1.0")` iff `memory_envelope_count > 0` on saves, absent on `PBEM` bundles); decode/import follow `§2.4` precedence and leave `MatchSession` and `ReplaySession` unchanged on failure. |
| **INV-5** | **Bounded Saves, Verified Memories & TurnStart/Terminal Boundary (`CINV-7`):** Structural bounds (`§2.2.1`), closed-form retention (`§2.3`), direct `sim_core::MemoryEnvelope` verification (`§2.2.2`), mid-turn-victory sealing, and clean-checkpoint recovery (`§2.2.5`) prevent unbounded saves, unverified memories, and deadlocked turns. |
| **INV-6** | **Pure-Rust `wasm32` Hygiene & Frozen Upstream Preservation:** `crates/match_protocol` obeys `§2.1` dependencies, compiles warning-free (`-D warnings`) on native and `wasm32-unknown-unknown`, passes `cargo fmt` and `cargo doc`, and leaves `PROTOCOL_ABI_VERSION`, `xtask check`, all upstream crates, and `packages/**` unchanged. |

### 2.6 External Versions

Pinned to workspace `rust-toolchain.toml` (`1.100.1`, Edition `2024`, `wasm32-unknown-unknown`) and workspace `Cargo.toml` versions consolidated in `§2.1`. Zero external HTTP APIs, SDKs, or models.

### 2.7 Trust Boundaries & Caller Authorization

* **Trusted-Peer v1 Scope:** Inbound `SaveContainer` and `PbemTurnBundle` payloads are parsed and verified per `§2.2` and `§2.4` as untrusted bytes for integrity, framing, and `CINV-3` hygiene; cryptographic sender authentication (Ed25519) is deferred (`§3.3`).
* **Direct Caller Boundary (`wasm_bridge`):** `wasm_bridge` is the sole direct workspace consumer (`§1.4`, `§2.1`). Live single-side accessors on `MatchSession` (`staff_dispatches_for_side`, `memory_envelope`, `fow_view`, `render_slice`, `theater_fow_slice`) bind caller-supplied `SideId` under the host boundary where `wasm_bridge` enforces active viewer identity (matching `fog_of_war::FowSession::fow_view`).
* **Live Match vs. Replay Separation:** Hosts must keep `MatchSession` and `ReplaySession` strictly separated and never construct `ReplaySession` to inspect pre-terminal state during an active live game (`§2.2.6`).

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope
* `crates/match_protocol` implementation, root `Cargo.toml` workspace registration (`members`, `default-members`), and verification suites per `§4.3.1`.

### 3.2 Explicit Non-Goals
* **Online Turn-Relay Server & Network Transport:** Out of scope for v1; `match_protocol` supplies only the transport-agnostic `match_id`/`turn_seq`/`idempotency_key` contract.
* **Storage & Browser Bindings:** File-system/`IndexedDB` TypeScript StorageAdapter I/O (`packages/`), `#[wasm_bindgen]` exports (`wasm_bridge`, Cut 14), and `PROTOCOL_ABI_VERSION` (`xtask`).
* **Gameplay Rules & AI Logic:** Owned entirely by `turn_engine` and upstream crates.

### 3.3 Deferred Options

| Option | Decision | Rationale |
| :--- | :--- | :--- |
| Asymmetric signing (Ed25519) & adversarial anti-tamper on `PBEM` bundles | **Deferred post-v1** | Trusted-peer v1 scope (`RSK-002`) needs only hash chains for accidental-corruption and divergence detection. |
| Schema/checkpoint migration scripts & minor-bump default elision | **Deferred / Rejected for v1** | Exact v1 equality with `IncompatibleVersion` rejection (`RSK-077`) keeps wire parsing strict. |
| Tight adversarial compression-ratio save-bomb defense | **Rejected for v1** | Dropped under trusted-friends v1 scope (`RSK-103`); v1 uses the generous `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` (`256 MiB`) operational OOM ceiling and `64 KiB` `SaveHeader` cap. |
| Full-log staff-dispatch export inside `SaveContainer` | **Rejected** | Excluded per `RSK-021`/`RSK-056` to keep saves bounded; full traces belong in optional CLI `.jsonl` sidecars. |
| `TurnExecutionStage` persistence inside `WorldState` for mid-turn checkpoints | **Rejected for v1** | `TurnStart` and sealed-terminal checkpoint boundaries eliminate mid-turn stage ambiguity without modifying frozen `sim_core` or `WorldStateHash`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `crates/match_protocol/Cargo.toml` | unit, linter |
| [ ] | `ProtocolReplayStep` wire enum & lossless `turn_engine::ReplayStep` conversions | unit, linter |
| [ ] | `SaveContainer` codec (`SaveHeader`, `SaveBody`, `CommittedTurnRecord`, `RetainedCheckpoint`, `StaffDispatchRecord`, `DispatchProvenance`, direct `sim_core::MemoryEnvelope` persistence) | unit, linter |
| [ ] | `PbemTurnBundle` codec (`PbemTurnBundle`, `PbemTurnBundleHeader`) | unit, linter |
| [ ] | `MatchSession` (private `TurnEngine`, recording `SimulationEngine` adapter, `seal_terminal_turn`, `recover_last_clean_turn`, post-victory cross-side accessors) | unit, linter |
| [ ] | `ReplaySession` (unified LRU keyframe cache, read-only metadata/cross-side accessors, `ReplayObserverSession` minting) | unit, linter |
| [ ] | Error taxonomy (`MatchProtocolError`, `MatchProtocolErrorCode`) & `CINV-3` scanner | unit, linter |
| [ ] | Root `Cargo.toml` workspace registration | linter |

### 4.2 Invariant & Requirement Coverage Table

All requirements and invariants below are verified via deterministic assertions.

| Requirement / Invariant | Primary Verification Tier | Verification Mapping |
| :--- | :--- | :--- |
| **G-1** | `linter` | `§4.3.1` #2 (`wasm32` build/tests), #3 (lint/fmt/doc), #4 (workspace checks) |
| **G-2** | `unit` | `§4.3.1` #1 (`SaveContainer` framing, `O(1)` header, DEFLATE, bounds, direct `MemoryEnvelope`) |
| **G-3** | `unit` | `§4.3.1` #1 (`PbemTurnBundle` delta export/import, exclusions, idempotency, zero-mutation failure) |
| **G-4** | `unit` | `§4.3.1` #1 (exact version matrix, `Option<String>` `memory_schema_version`, `deny_unknown_fields`, `CINV-3`) |
| **G-5** | `unit` | `§4.3.1` #1 (`MatchSession` private engine, `ProtocolReplayStep`, mid-turn victory, recovery, hash chain) |
| **G-6** | `unit` | `§4.3.1` #1 (`ReplaySession` unified LRU, replay stepping, cross-side & `ReplayObserverSession`), #2 |
| **G-7** | `unit` | `§4.3.1` #1 (17 non-reflecting codes, typed `fog_of_war` errors), #4 (`PROTOCOL_ABI_VERSION` intact) |
| **INV-1** | `unit` | `§4.3.1` #1 (`u32_be` hash chain, action-only replay), #2 (native vs. `wasm32` bit-identical parity) |
| **INV-2** | `unit` | `§4.3.1` #1 (private `TurnEngine`, `PBEM` exclusions, side ownership, post-victory gating, `ReplayObserverSession`) |
| **INV-3** | `unit` | `§4.3.1` #1 (`CINV-3` raw-key + string-value + `payload_utf8` scan, WWII prose pass, metadata caps) |
| **INV-4** | `unit` | `§4.3.1` #1 (precedence checks, `IncompatibleVersion` over `SerializationError`, zero-mutation failure) |
| **INV-5** | `unit` | `§4.3.1` #1 (checkpoint bounds/750-turn gap, `from_checkpoint`, `verify_for_world`, terminal sealing, recovery) |
| **INV-6** | `linter` | `§4.3.1` #2 (`wasm32` build), #3 (`fmt`/`clippy -D warnings`/`doc`), #4 (`xtask check`, frozen crates) |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native unit & integration tests:** `cargo test -p match_protocol` covering:
   * `ProtocolReplayStep` round-trip JSON encoding (`kind`-tagged empty-object struct variants, `deny_unknown_fields`, zero `serde#2294` failures) and lossless `From`/`Into` conversions with `turn_engine::ReplayStep`;
   * `SaveContainer` round-trip encoding/decoding (`OHSV` frame, `>= 9 B` framing, `O(1)` `inspect_save_header`, `body_sha256` before decompression, `MAX_SAVE_HEADER_BYTES`, raw RFC 1951 `DeflateEncoder`/`DeflateDecoder` at `Compression::new(6)`, `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` `Take` cap, `decoder.total_in()` trailing-byte rejection, `SaveHeader`-vs-`SaveBody` cross-checks including `Option<String>` `idempotency_key` and `memory_schema_version`, 16-hex `match_seed`, and every retained checkpoint validated via `WorldState::from_checkpoint`);
   * Exact-match version matrix and raw-JSON precedence (future-version envelopes with unknown fields return `IncompatibleVersion`, forbidden keys return `CredentialRejected` before `deny_unknown_fields`), plus strict `#[serde(deny_unknown_fields)]` rejection on every wire struct;
   * Deterministic checkpoint retention (`§2.3`) capping strictly at `MAX_RETAINED_CHECKPOINTS = 16` (preserving `0` and latest `turn_seq`), including a 750-turn worst-case gap and determinism check; `TurnStart`/sealed-terminal save boundaries (`to_save_bytes` rejects pending steps and poisoned engine, permits sealed victorious matches); `MatchSession::recover_last_clean_turn` restoring unpoisoned state with `FowTracker` `state_revision` reset to `1`;
   * Sliding-window `StaffDispatchRecord` (`<= 256`, `sim_core::RoleId`/`StageId`, monotonic `sequence: u32`, oldest/lowest-`sequence` FIFO eviction, Cut 7 `DispatchProvenance`, scenario `major_power_id` -> `SideId` check, `turn_seq <= current_turn_seq`, poison guard, side filtering, and `victor().is_some()`-gated `all_staff_dispatches`);
   * `CINV-3` scanner across `match_id`, `idempotency_key`, dispatches, provenance, raw JSON, and `sim_core::MemoryEnvelope::payload_utf8` on writes and loads (rejecting forbidden keys, URL schemes, `userinfo@`, query secrets, auth prefixes, boundary-anchored `sk-`/`AIza`/`ghp_`; allowing `input_tokens`/`output_tokens`/`cached_input_tokens` and benign WWII prose `"task-force"`, `"Kursk-Orel"`, `"authorized"`, `"secret orders"`, `"token resistance"`); metadata byte-cap rejections;
   * Direct `Vec<sim_core::MemoryEnvelope>` persistence canonically sorted/unique by `(major_power_id, bank_kind)`, verified via `from_verified_json` / `verify()` + `verify_for_world` (rejecting mismatched `SideId`, unknown power, future `turn_updated`, duplicate slot, or digest mismatch), `MAX_MEMORY_PAYLOAD_BYTES`, poison write guard, and `victor().is_some()`-gated `all_memory_envelopes`;
   * `MatchSession` live privacy & recording boundary (zero `engine()`/`engine_mut()`, `recording_engine_mut` appends `Ok` steps and rejects unkeyed `end_turn()`, typed `fog_of_war` `ValidationErrorCode` preservation, `seal_terminal_turn` mid-turn-victory sealing without trailing `EndTurn`, post-victory mutation lock, and `state_revision` reset notification on load/import/recovery);
   * `PbemTurnBundle` export/import using `u32_be`-framed `SHA-256` hash chains binding `campaign_turn`, `active_side`, and `active_power`: peer replay parity, strict private-state exclusions, interior-`EndTurn` rejection, terminal-victory omission acceptance iff final step sets `victor().is_some()`, `chain_hash` verification *before* idempotency and replay, strict duplicate `AlreadyApplied` equality (including `prev_chain_hash` and `steps`), `IdempotencyConflict`, `SessionPoisoned`/`TurnStart`/`victor().is_none()` preconditions, local dispatch/memory preservation on success, and byte-identical failure rollback;
   * `ReplaySession` constructors (`from_save_bytes`, `victor().is_some()`-gated `from_completed_session`), initial `current_turn_seq == 0`, unified `max_cache_bytes: u64` LRU eviction (including baseline checkpoints, Turn-0 regeneration on miss without livelock, single-entry-exceeds-cap pass-through, zero-allocation byte counting, checked `u64`/`u32` `ReplayCacheStats`), `ReplayTurnOutOfRange` zero-mutation boundaries on `step_forward`/`step_backward`/`jump_to_turn`, hash divergence detection, read-only metadata/dispatch/memory accessors, and pre-terminal `fog_of_war::ReplayObserverSession` projection;
   * Non-reflecting static error templates across all 17 `MatchProtocolErrorCode` variants.
2. **WebAssembly parity:** `cargo test --target wasm32-unknown-unknown -p match_protocol` asserting bit-identical `SaveContainer` round-trip, `PbemTurnBundle` export/import, `u32_be` `chain_hash`, `WorldStateHash`, and unified LRU eviction against pinned native digests.
3. **Static lint, formatting & docs:** `cargo fmt --all -- --check`, `cargo clippy -p match_protocol --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings`, `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`.
4. **Workspace & contract preservation:** Full workspace `cargo test` across `default-members`, `cargo run -p xtask -- check` (unchanged `PROTOCOL_ABI_VERSION` and generated output), and zero edits to upstream crates or `packages/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
