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

`crates/match_protocol` is the pure-Rust, transport-agnostic match session, portable save-container, relay-ready play-by-email (`PBEM`) delta turn-bundle, hash-chain integrity, and read-only keyframed replay subsystem for `open-hex`. It sits immediately above `turn_engine` (`crates/turn_engine`) and exposes opaque binary/JSON envelopes, plain serializable header structs, and session handles exclusively to `wasm_bridge` (Cut 14), which serves `web_client` (Cut 16) and the `llm_orchestrator` (Cut 7) CLI (`standard_ai` is decoupled). File-system and `IndexedDB` StorageAdapter I/O live strictly inside TypeScript `packages/`.

`match_protocol` owns no gameplay rules, Fog-of-War projection filters, AI planners, WebAssembly bindings, or disk/network I/O. It persists and verifies exact-match versioned artifacts referencing static scenarios solely by `sim_core::ScenarioBundleHash`, records explicit Stage 2 brackets (`BeginStage2`/`FinishStage2` framing Stage 2 planning steps) and `EndTurn` steps using a crate-owned serializable step enum, and acts as the architectural sole minter of `fog_of_war::ReplayObserverSession` for pre-terminal replay viewing (`§2.2.6`, `RSK-134`).

### 1.2 Problem Statement

With `turn_engine` complete, `open-hex` executes deterministic multi-domain turns and in-memory replays, but lacks a durable, verifiable session protocol:

1. **Bounded portable saves:** No exact-match versioned container stores bounded `TurnStart` or sealed-terminal checkpoints, compressed action history, hash chains, sliding-window dispatches, and verified faction-scoped `MemoryEnvelope` records without bloating RAM or leaking `CINV-3` credentials (`§2.2.2`, `§2.3`, `§2.4`).
2. **Relay-ready `PBEM` deltas:** No single-turn bundle separates shareable turn actions from private faction state while supporting idempotent re-import and accidental-corruption / divergence detection among trusted peers (`§2.2.3`, `§2.2.4`).
3. **Safe live session boundary:** No transport-agnostic `MatchSession` isolates `TurnEngine`, enforces `TurnStart`/sealed-terminal checkpoint boundaries (`§3.3`), handles mid-turn victory and poisoned-session recovery, and validates inbound bundles atomically (`§2.2.5`).
4. **RAM-bounded replay observation:** No read-only `ReplaySession` caps `WorldDynamicState` keyframe RAM for WebAssembly while gating pre-terminal `fog_of_war::ReplayObserverSession` projection (`§2.2.6`, `RSK-134`).

### 1.3 Measurable Goals

| Goal ID | Measurable Objective |
| :--- | :--- |
| **G-1** | Deliver pure-Rust `crates/match_protocol` compiling cleanly on native Rust and `wasm32-unknown-unknown` with zero C `-sys` dependencies, zero `HashMap`/`HashSet`, zero floats, and zero TypeScript StorageAdapter I/O (`§2.1`). |
| **G-2** | Deliver framed `SaveContainer` encoding/decoding with `O(1)` uncompressed `SaveHeader` inspection, `body_sha256` verification, bounded checkpoints (`§2.3`), sliding-window staff dispatches, deflate-compressed UTF-8 JSON `SaveBody`, and verified `sim_core::MemoryEnvelope` slots (`§2.2.2`). |
| **G-3** | Deliver relay-ready single-turn delta `PbemTurnBundle` export/import carrying `match_id`, `turn_seq`, `idempotency_key`, and hash-chain links while excluding private state, enforcing idempotent duplicate checks, and failing closed with zero mutation (`§2.2.3`, `§2.2.5`). |
| **G-4** | Enforce exact v1 version equality across `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, and conditional `memory_schema_version` (`§2.2.2`), strict `deny_unknown_fields`, and `CINV-3` credential/URL rejection (`§2.2.2`, `§2.4`). |
| **G-5** | Deliver `MatchSession` keeping `TurnEngine` private, recording `ProtocolReplayStep` (`§2.2.2`), handling mid-turn victory and clean-checkpoint recovery, maintaining hash chains, and importing `PBEM` bundles atomically (`§2.2.4`, `§2.2.5`). |
| **G-6** | Deliver strictly read-only `ReplaySession` with one unified `max_cache_bytes`-bounded LRU keyframe cache, action-only `turn_engine::replay_steps` jumping/stepping, cross-side replay inspection, and sole architectural minting of `fog_of_war::ReplayObserverSession` (`§2.2.6`). |
| **G-7** | Enforce a closed non-reflecting error taxonomy (`MatchProtocolError`, `MatchProtocolErrorCode`), preserve typed `fog_of_war` validation/engine errors on live methods, and expose a pure-Rust envelope/header/session API to `wasm_bridge` without modifying upstream crates or `PROTOCOL_ABI_VERSION` (`§2.1`, `§2.4`). |

### 1.4 References & Terminology

* **Traceability IDs:** `CINV-*` core invariants and `RSK-*` finding IDs resolve to `docs/openspec/architecture_brief.md`; `REV-*` design-review IDs resolve to `docs/openspec/specs/match_protocol/goldfish_review_report.md` and `architecture_brief.md` review annotations.
  * `CINV-1`: Bit-identical deterministic `sim_core::WorldStateHash` across native, `wasm32`, and action-only replay without invoking AI or tactical planners.
  * `CINV-2`: Strict Fog-of-War isolation; zero unspotted enemy ground truth, `action_seq`, hidden opponent stockpiles/plans, or opposing-faction LLM text exposed to live players or outbound `PBEM` bundles.
  * `CINV-3`: Zero credentials, API keys, tokens, or `baseUrl` values persisted or reflected in saves, `PBEM` bundles, provenance records, or errors.
  * `CINV-4`: Zero-mutation fail-closed rejection of invalid, mismatched, corrupted, or unknown-field inputs, and forward-only committed execution.
  * `CINV-7`: Strict faction scoping, deterministic bounded memory retention, and accurate context handoff across turns via `MemoryEnvelope` persistence.
* **Acronyms:** `PBEM` (play-by-email).
* **Cut Numbers:** `Cut 7` (`llm_orchestrator`), `Cut 14` (`wasm_bridge`), and `Cut 16` (`web_client`) refer to the implementation roadmap in `docs/openspec/architecture_brief.md` `§5`.
* **Version & Size Constants (frozen, exact-match in v1):** `sim_core::SCHEMA_VERSION` (`"1.0"`), `sim_core::RULESET_VERSION` (`"1.0"`), `sim_core::CANONICAL_HASH_VERSION` (`"1.0"`), `sim_core::MEMORY_SCHEMA_VERSION` (`"1.0"`), `sim_core::MAX_MEMORY_PAYLOAD_BYTES` (`4_194_304` bytes), and `match_protocol::PROTOCOL_VERSION` (`"1.0"`).

---

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    caller["Direct Consumer: wasm_bridge (serves web_client & llm_orchestrator CLI; StorageAdapter in packages/)"]
    session["MatchSession (Private TurnEngine, Checkpoints, Chain, PBEM)"]
    replay["ReplaySession (Read-Only, Unified LRU Cache, ReplayObserverSession)"]
    codec["Framed Envelopes: SaveContainer (OHSV) & PbemTurnBundle (UTF-8 JSON)"]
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
* Production dependencies: internal workspace path dependencies `sim_core = { path = "../sim_core" }`, `fog_of_war = { path = "../fog_of_war" }`, `turn_engine = { path = "../turn_engine" }`; external crates pinned via root `Cargo.toml` (`{ workspace = true }`): `serde = "1.0.229"` (`features = ["derive"]`), `serde_json = "1.0.154"`, `flate2 = "1.1.11"` (`default-features = false`, `features = ["miniz_oxide"]` — pure-Rust zero-C-`-sys` compression for `wasm32` per `RSK-085`), `sha2 = "0.11.1"`, `thiserror = "2.0.21"`. Zero WebAssembly bindings, zero codegen features (`schemars`/`ts-rs`), zero `HashMap`/`HashSet`, zero floating-point math, zero filesystem/network/clock imports, and zero edits to existing frozen upstream crates or `packages/**` (`RSK-037`).
* Development-only dependencies: `scenario_schema = { path = "../scenario_schema" }`, plus external workspace-pinned `wasm-bindgen = "=0.2.130"` and `wasm-bindgen-test = "0.3.80"` (under `wasm32-unknown-unknown` dev-dependencies).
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
| `MAX_SAVE_BODY_UNCOMPRESSED_BYTES` | `268_435_456` (`256 MiB`) | Operational decode and outbound encode ceiling (`Take` limit = `+ 1` byte on decode) preventing runaway OOM on malformed DEFLATE streams (`§2.2.2`, `§3.3`). |
| `MAX_PBEM_BUNDLE_BYTES` | `16_777_216` (`16 MiB`) | Operational byte cap on UTF-8 JSON `PbemTurnBundle` inputs (pre-parse) and outbound encoded output (`§2.2.5`, `§2.4`). |

#### 2.2.2 Wire Types & Framed Portable Save Container (`SaveContainer`)

**Canonical Wire Conventions:**
* **Canonical JSON:** Compact `serde_json::to_vec` (zero pretty-printing whitespace) over structs in declaration order and `BTreeMap` key order (no `HashMap` or `preserve_order`).
* **`Option<T>` encoding:** Standard `serde` explicit `null` emission (no `skip_serializing_if`) on encode; decode accepts explicit `null` or absent keys.
* **`sim_core::DigestHex`:** Reused directly (lowercase 64-character hex string matching `^[0-9a-f]{64}$`).
* **`match_seed` (wire):** 16-character lowercase hex string matching `^[0-9a-f]{16}$` (wire-identical to `tactical_executor::MatchSeedHex`, with lossless conversion to/from `u64`), avoiding JavaScript 53-bit precision loss across `wasm_bridge`.
* **`ProtocolReplayStep`:** Crate-owned strict `serde` wire enum (because frozen `turn_engine::ReplayStep` lacks `serde` derives) using pinned `kind`-tagged JSON objects with `#[serde(deny_unknown_fields)]` and empty-object struct payloads on zero-argument variants (avoiding `serde#2294` unit-variant `deny_unknown_fields` deserialization failures), with lossless `From`/`Into` conversions to/from `turn_engine::ReplayStep`:
  * `BeginStage2 {}` (`"kind": "begin_stage2"`)
  * `FinishStage2 {}` (`"kind": "finish_stage2"`)
  * `ApplyAction { action: sim_core::TurnAction }` (`"kind": "apply_action"`)
  * `EndTurn {}` (`"kind": "end_turn"`)

**Binary Frame & Codec (`SaveContainer`):** `SAVE_CONTAINER_MAGIC` (`4` bytes) + `SAVE_FORMAT_VERSION` (`1` byte) + `header_len_le` (`4` bytes little-endian `u32`, `<= MAX_SAVE_HEADER_BYTES`) + uncompressed UTF-8 JSON `SaveHeader` + raw RFC 1951 DEFLATE-compressed UTF-8 JSON `SaveBody` via `flate2::write::DeflateEncoder` / `flate2::read::DeflateDecoder` at fixed `Compression::new(6)` (`GzEncoder` and `ZlibEncoder` are explicitly banned). Outbound encoding enforces `header_json.len() <= MAX_SAVE_HEADER_BYTES` and `body_json.len() <= MAX_SAVE_BODY_UNCOMPRESSED_BYTES` (`InvalidFormat`). Decode executes `§2.4` `SaveContainer` steps 1–13. Scenarios are referenced solely by `sim_core::ScenarioBundleHash`, never embedded (`REV-075`).

**Type Visibility:** `SaveHeader`, `PbemTurnBundleHeader`, `PbemTurnBundle`, `ProtocolReplayStep`, `StaffDispatchRecord`, and `DispatchProvenance` (plus opaque `SaveContainer` bytes, `MatchSession`, `ReplaySession`, and error/outcome DTOs) are public; `SaveBody`, `RetainedCheckpoint`, and the `§2.4` Step 8 unverified memory-envelope mirror are crate-internal (non-public) wire types (`§2.1`).

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`SaveHeader`** | Uncompressed `O(1)`-inspectable metadata (`#[serde(deny_unknown_fields)]`): `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version` (exact-match `String` per `§1.4`), `memory_schema_version: Option<String>` (strictly `None` iff `memory_envelope_count == 0`, strictly `Some(sim_core::MEMORY_SCHEMA_VERSION)` iff `memory_envelope_count > 0`), `scenario_bundle_hash: sim_core::ScenarioBundleHash`, `match_id: String` (per `§2.2.1`), `match_seed: String` (16-hex wire format), `turn_seq: u32` (count of sealed power turns, `0` before first seal), `idempotency_key: Option<String>` (strictly `None` iff `turn_seq == 0`, strictly `Some(turn_records.last().idempotency_key)` iff `turn_seq >= 1`; per `§2.2.1`), `initial_state_hash: WorldStateHash`, `latest_state_hash: WorldStateHash` (equal to `initial_state_hash` at `turn_seq == 0`), `latest_chain_hash: sim_core::DigestHex` (equal to genesis `chain_hash` at `turn_seq == 0`), `body_sha256: sim_core::DigestHex` (SHA-256 of raw compressed `SaveBody` bytes), `retained_checkpoint_count: u32` (`1` at `turn_seq == 0`, `2..=16` at `turn_seq >= 1`), `retained_dispatch_count: u32` (`0` when `turn_seq == 0`, `<= MAX_RETAINED_STAFF_DISPATCHES` when `turn_seq >= 1`), `memory_envelope_count: u32`, `victor: Option<PlayableSide>` (sourced from `TurnEngine::victor()`). |
| **`SaveBody`** *(crate-internal, non-public)* | Compressed payload (`#[serde(deny_unknown_fields)]`): `turn_records: Vec<CommittedTurnRecord>` (contiguous 1-based `1..=header.turn_seq`), `checkpoints: Vec<RetainedCheckpoint>` (`1..=16`, strictly ascending `turn_seq`, containing `0` and `header.turn_seq`), `staff_dispatches: Vec<StaffDispatchRecord>` (`<= MAX_RETAINED_STAFF_DISPATCHES`, strictly ascending `sequence`), `memory_envelopes: Vec<sim_core::MemoryEnvelope>` (flat wire format; slot ordering and verification below). |
| **`CommittedTurnRecord`** | One sealed power turn: `turn_seq: u32` (1-based sealed power-turn counter), `campaign_turn: u32` (game-wide calendar turn), `active_side: PlayableSide`, `active_power: MajorPowerId`, `idempotency_key: String` (per `§2.2.1`), `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: sim_core::DigestHex`, `chain_hash: sim_core::DigestHex`, `steps: Vec<ProtocolReplayStep>` (non-empty, zero interior `EndTurn`; final step is `EndTurn` unless terminal victory omits it — checked structurally on load per `§2.4` Step 11 and during replay in `import_turn_bundle` / `ReplaySession::jump_to_turn`). |
| **`RetainedCheckpoint`** *(crate-internal, non-public)* | Bounded snapshot captured at a `TurnStart` or sealed-terminal boundary (`turn_seq: u32`, `state_hash: WorldStateHash`, `dynamic_state: sim_core::WorldDynamicState`), retained per `§2.3`. Every checkpoint is validated on load via `WorldState::from_checkpoint` (`compute_hash() == state_hash == expected_hash`, where `expected_hash` is `initial_state_hash` for `turn_seq == 0` and `turn_records[turn_seq - 1].post_state_hash` for `turn_seq >= 1`, matching `match_seed`), followed by `match_protocol`'s explicit assertion `world.turn_meta().combat_support.is_none()` (transient combat support: mid-attack temporary support state on `turn_meta()`, cleared on attack exit) and `§2.4` Step 10 genesis/interior invariants. |
| **`StaffDispatchRecord`** | Sliding-window non-secret dispatch & provenance entry (`sequence: u32`, `turn_seq: u32` 1-based power-turn sequence `>= 1`, `campaign_turn: u32` `>= 1`, `side_id: SideId`, `major_power_id: MajorPowerId`, `role_id: sim_core::RoleId`, `stage_id: sim_core::StageId`, `summary_text: String` per `§2.2.1`, `provenance: DispatchProvenance`). Shared rules (write & load): `major_power_id` exists in `StaticScenario` with immutable side matching `side_id`, `major_power_id` and `side_id` match the turn's owner (`turn_records[turn_seq - 1].active_power`/`active_side` for sealed `turn_seq <= current_turn_seq`; `self.active_power()`/`self.active_side_id()` for open-turn `turn_seq == current_turn_seq + 1`), `campaign_turn >= 1` matches `turn_records[turn_seq - 1].campaign_turn` (or `self.turn()` when open-turn), `sim_core::RoleId`/`StageId` self-validating slug invariants suffice (no `role_topology()` membership enforcement), and `sequence` is strictly monotonic ascending. Exceeding `MAX_RETAINED_STAFF_DISPATCHES` evicts the oldest/lowest-`sequence` entry (FIFO; `§3.3`). |
| **`DispatchProvenance`** | Non-secret execution metadata aligned with Cut 7 `RoleDispatchRecord`: `provider_id: String`, `model_id: String`, `prompt_static_hash: sim_core::DigestHex`, `schema_hash: sim_core::DigestHex`, `input_tokens: u32`, `output_tokens: u32`, `cached_input_tokens: u32`, `attempts: u32`, `fallback_used: bool`, `fallback_cause: Option<String>` (byte caps per `§2.2.1`). Audited by `§2.4` `CINV-3` scanning. |
| **`memory_envelopes` (`Vec<sim_core::MemoryEnvelope>`)** | Stored directly without an outer double-wrapper (`REV-007`), uniquely keyed and canonically sorted by `(major_power_id, bank_kind)`. Each envelope's `payload_utf8` is bounded by `sim_core::MAX_MEMORY_PAYLOAD_BYTES` (`§1.4`), decoded on load per `§2.4` Step 8, verified in a single pass via `verify_for_world()` per `§2.4` Step 12, and audited by `§2.4` `CINV-3` scanning. `SaveHeader::body_sha256` paired with `MemoryEnvelope::payload_digest` satisfies `RSK-049`/`RSK-077` raw-byte digest verification. |

#### 2.2.3 Relay-Ready Delta `PBEM` Turn Bundle (`PbemTurnBundle`)

A `PbemTurnBundle` carries strictly one sealed power turn's action delta and hash-chain link for trusted-peer turn exchange (`RSK-002`, `RSK-015`, `RSK-021`, `RSK-133`), encoded as strict UTF-8 JSON (`#[serde(deny_unknown_fields)]`):

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`PbemTurnBundleHeader`** | `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version` (exact match per `§1.4`; **strictly NO `memory_schema_version`**), `scenario_bundle_hash: sim_core::ScenarioBundleHash`, `match_id: String`, `turn_seq: u32` (1-based sealed turn index), `campaign_turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `idempotency_key: String`, `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: sim_core::DigestHex`, `chain_hash: sim_core::DigestHex`. |
| **`PbemTurnBundle`** | `{ header: PbemTurnBundleHeader, steps: Vec<ProtocolReplayStep> }`. Follows the trailing-`EndTurn` / terminal-victory rule of `CommittedTurnRecord` (`§2.2.2`) and excludes all staff dispatches, agent memories, provenance records, checkpoints, and credential/URL fields (`CINV-2`, `CINV-3`). Bounded pre-parse and on outbound encode by `MAX_PBEM_BUNDLE_BYTES` (`§2.2.1`). |

*(Trusted-peer scope and Ed25519 deferral are defined in `§2.7` and `§3.3`.)*

#### 2.2.4 Hash-Chain Definition

Hash-chain framing is owned by `match_protocol` (modeled on `sim_core::hash`), hashing into `SHA-256` and returning `sim_core::DigestHex` with exact byte-level layout:

* **Domain Tag (raw ASCII, no length prefix):** `"open-hex:match-protocol:chain:v1"`
* **Genesis (`turn_seq == 0`):** raw domain tag + tag byte `0x00` + `scenario_bundle_hash` (raw 32 bytes) + `match_id` (`u32_be(len) || utf8_bytes`) + `match_seed` (`u32_be(len) || utf8_bytes`, 16-char lowercase hex) + `initial_state_hash` (raw 32 bytes).
* **Per-turn link (`turn_seq >= 1`):** raw domain tag + tag byte `0x01` + `prev_chain_hash` (raw 32 bytes) + `turn_seq` (`u32_be`) + `campaign_turn` (`u32_be`) + `active_side` (`u32_be(len) || utf8_bytes`, pinned to lowercase `"allies"`/`"axis"`) + `active_power` (`u32_be(len) || utf8_bytes`, validated slug bytes) + `idempotency_key` (`u32_be(len) || utf8_bytes`) + `prev_state_hash` (raw 32 bytes) + `post_state_hash` (raw 32 bytes) + `canonical_steps_json_bytes` (`u32_be(len) || bytes`, compact canonical JSON per `§2.2.2` of `Vec<ProtocolReplayStep>`).

Fixed-width tags/digests/scalars paired with `u32_be` length-prefixed variable fields bind metadata and steps without string-delimiter collisions. Every variable-length field encodes its byte length via checked `u32::try_from(bytes.len())`, mapping overflow to `MatchProtocolErrorCode::IntegerOverflow`.

#### 2.2.5 Transport-Agnostic `MatchSession` API

`MatchSession` owns a strictly private `turn_engine::TurnEngine`, `match_id`, `match_seed` (`u64` internally; 16-char lowercase hex on wire), `current_turn_seq: u32`, `initial_state_hash`, `latest_chain_hash`, committed `turn_records`, open current-turn `pending_steps` (cleared on every committed seal or recovery), `checkpoints` (bounded `TurnStart` and sealed-terminal snapshots), `staff_dispatches` (sliding window), and `memory_envelopes` (`BTreeMap<(MajorPowerId, MemoryBankKind), sim_core::MemoryEnvelope>`).

* **No raw engine exposure:** `TurnEngine` is strictly private (no `engine()` or `engine_mut()`). `MatchSession` exposes `CINV-2`-safe read forwarders: `turn`, `active_side` (`PlayableSide` faction enum), `active_side_id` (`SideId` stable side identifier), `active_power`, `victor`, `stage`, `state_hash`, `is_poisoned` (write-fence latch triggered by a post-write engine fault), `victory_points`, `role_topology`, `fow_view`, `active_fow_view`, `theater_fow_slice`, `render_slice`, `stage2_validation_view`, sealed-victory-gated `observer_view` / `observer_render_slice`, `turn_event_log`, `combat_reports`, and `validate_action`.
* **Typed error preservation:** Live action and validation wrappers (`validate_action`, `begin_stage2`, `finish_stage2`, `apply_action`, plus `recording_engine_mut`) preserve typed `fog_of_war::ValidationError` / `FowError` / `ApplyActionError` semantics so `CINV-4` own-side `ValidationErrorCode`s are never flattened into `MatchProtocolErrorCode::EngineError`. `MatchSession::victory_points()` maps `turn_engine::TurnEngineError`: `SessionPoisoned -> SessionPoisoned`, `Fow(StageViolation) -> InvalidBoundary`, and other `TurnEngineError -> EngineError`.
* **Post-victory mutation lock & sealed-victory gate:** Whenever `is_poisoned()`, live action wrappers and `recording_engine_mut` reject with `FowErrorCode::StageViolation` (`ApplyActionError::Engine(StageViolation)`). Otherwise, whenever `victor().is_some()` — including during the unsealed mid-turn victory window before `seal_terminal_turn` — `begin_stage2`, `finish_stage2`, `apply_action` (including via `recording_engine_mut`), and `end_turn` reject with `FowErrorCode::MatchEnded` (`ApplyActionError::Engine(MatchEnded)`) without mutating state. The **sealed-victory gate** requires `!is_poisoned() && pending_steps.is_empty() && victor().is_some()`: once satisfied, `seal_terminal_turn` and next-turn `import_turn_bundle` (`§2.4` Step 7) reject with `InvalidBoundary` while idempotent re-import of committed turns (`§2.4` Step 6) remains permitted; `MatchProtocol`-typed gated accessors (`all_staff_dispatches`, `all_memory_envelopes`, `ReplaySession::from_completed_session`) return `SessionPoisoned` if poisoned and `InvalidBoundary` if unsealed or non-terminal; and `FowError`-typed observer projections (`observer_view`, `observer_render_slice`, including via `recording_engine_mut`) return `FowErrorCode::ObserverNotAllowed` whenever poisoned, unsealed, or non-terminal.
* **`state_revision` reset note:** Rebuilding `TurnEngine::from_world_unmodified` on `from_save_bytes`, `import_turn_bundle` (`Applied`), and `recover_last_clean_turn` resets `fog_of_war::FowTracker`'s per-side `state_revision` back to `1`; downstream consumers (`wasm_bridge` / `map_renderer`) must invalidate cached chunk revisions after those calls.

| Entry Point | Contract / Behavior |
| :--- | :--- |
| `MatchSession::new` | Validates `match_id` (`§2.2.1`) + `CINV-3`, initializes `TurnEngine::from_static_scenario`, computes `initial_state_hash` and genesis `chain_hash`, sets `current_turn_seq = 0`, and stores Turn-0 `TurnStart` checkpoint. |
| `MatchSession::from_save_bytes` | Executes `§2.4` `SaveContainer` steps 1–13 and rebuilds `TurnEngine::from_world_unmodified` from the latest verified checkpoint (triggering the `state_revision` reset above). |
| `MatchSession::inspect_save_header` | `O(1)` uncompressed header inspection executing `§2.4` `SaveContainer` steps 1–4 without decompressing `SaveBody`. |
| `MatchSession::to_save_bytes` | Requires `!is_poisoned()`, `pending_steps.is_empty()`, `(stage() == TurnStart || victor().is_some())`, zero unsealed dispatches (`all(\|d\| d.turn_seq <= current_turn_seq)`, else `InvalidBoundary`), explicit `world.turn_meta().combat_support.is_none()` assertion (`InvalidBoundary`), and outbound byte ceilings `header_json.len() <= MAX_SAVE_HEADER_BYTES` and `body_json.len() <= MAX_SAVE_BODY_UNCOMPRESSED_BYTES` (`InvalidFormat`), then encodes `SaveContainer` (`§2.2.2`). |
| `MatchSession::recording_engine_mut` | Returns a scoped `fog_of_war::SimulationEngine` adapter wrapping the private engine that obeys the poisoned guard, post-victory lock, typed error preservation, and sealed-victory gate on `observer_view` / `observer_render_slice` (above); appends `begin_stage2`, `finish_stage2`, and `apply_action` to `pending_steps` strictly on `Ok(...)`; and rejects unkeyed `end_turn()` with `FowErrorCode::StageViolation`. |
| `MatchSession::begin_stage2` / `finish_stage2` / `apply_action` | Forwards to the private engine subject to the poisoned guard, post-victory lock, and typed error preservation above; appends the corresponding `ProtocolReplayStep` to `pending_steps` strictly on `Ok(...)`. |
| `MatchSession::end_turn` | Pre-mutation barrier checks `!is_poisoned()`, `stage() != Stage2Strategic` (`InvalidBoundary`, matching `victory_points()`'s `Fow(StageViolation) -> InvalidBoundary` mapping), `victor().is_none()`, `idempotency_key` (`§2.2.1`) + `CINV-3`, and `current_turn_seq.checked_add(1)`. Takes `prev_state_hash` from the current `TurnStart` checkpoint (`self.checkpoints.last().state_hash`) while snapshotting `campaign_turn`, `active_side: PlayableSide` (because `EndTurnResult` returns `SideId`), and `active_power` from the live engine immediately *before* calling `TurnEngine::end_turn()`. On `Ok`, appends `ProtocolReplayStep::EndTurn`, seals `CommittedTurnRecord`, computes `chain_hash`, increments `current_turn_seq`, clears `pending_steps`, appends and prunes `TurnStart` checkpoint (`§2.3`), and returns `(EndTurnResult, PbemTurnBundle)`. On error without poison, `pending_steps` and committed state remain untouched. |
| `MatchSession::seal_terminal_turn` | For mid-turn victory only (`!is_poisoned()`, `victor().is_some()`, `!pending_steps.is_empty()`, valid `idempotency_key`, checked `current_turn_seq + 1`). Takes `prev_state_hash` from `self.checkpoints.last().state_hash` and snapshots `campaign_turn`/`active_side`/`active_power` from the live engine; seals final `CommittedTurnRecord` and `PbemTurnBundle` directly from `pending_steps` and current `state_hash()` without calling `TurnEngine::end_turn()` or appending trailing `EndTurn`; advances `current_turn_seq`; clears `pending_steps`; captures and prunes the sealed-terminal checkpoint (`§2.3`); and unlocks sealed-victory APIs. |
| `MatchSession::recover_last_clean_turn` | Gated strictly on `self.is_poisoned()`, failing closed with `InvalidBoundary` (zero mutation) on any unpoisoned session. Restores a fresh unpoisoned `TurnEngine::from_world_unmodified` from the latest verified checkpoint in `self.checkpoints`, clears `pending_steps`, discards any unsealed dispatches (`turn_seq > current_turn_seq`), preserves committed `turn_records`, sealed `staff_dispatches`, and `memory_envelopes`, and triggers the `state_revision` reset above. |
| `MatchSession::export_turn_bundle` | Returns the sealed delta `PbemTurnBundle` for `turn_seq` (`UnknownTurn` if absent). |
| `MatchSession::encode_turn_bundle_json` / `decode_turn_bundle_json` | Strict canonical JSON encoding/decoding (`§2.2.3`) per `§2.4` `import_turn_bundle` Step 2; `encode_turn_bundle_json` also enforces `encoded_json.len() <= MAX_PBEM_BUNDLE_BYTES` (`InvalidFormat`). |
| `MatchSession::import_turn_bundle` | Executes `§2.4` `import_turn_bundle` steps 1–8. On `AlreadyApplied`, leaves all fields unchanged; on `Applied`, swaps in the rebuilt engine (triggering the `state_revision` reset above), sealed record, `current_turn_seq`, `latest_chain_hash`, and pruned checkpoint (`§2.3`), preserving local `staff_dispatches` and `memory_envelopes`. Any error leaves `MatchSession` byte-identical. |
| `MatchSession::record_staff_dispatch` | Rejects if poisoned (`SessionPoisoned`). When victory is sealed (`§2.2.5`), enforces `1 <= turn_seq <= current_turn_seq` (`InvalidBoundary` otherwise, including Turn-0 instant victory); otherwise computes the open-turn upper bound via `current_turn_seq.checked_add(1)` (`IntegerOverflow` on `u32::MAX`) and enforces `1 <= turn_seq <= current_turn_seq + 1` (`InvalidBoundary` otherwise). Validates `§2.2.2` shared `StaffDispatchRecord` rules, strictly ascending `sequence: u32`, metadata byte caps (`§2.2.1`), and `CINV-3`, appending and evicting per `§2.2.2`. |
| `MatchSession::set_memory_envelope` / `memory_envelope` | Write rejects if poisoned (`SessionPoisoned`); checks caller-bound `SideId` against `major_power_id`'s immutable scenario `SideId` (`InvalidBoundary` on unknown power or mismatch, symmetric to live reads; host auth per `§2.7`); validates via single-pass `verify_for_world(world, &major_power_id, bank_kind)` (no redundant pre-`verify_for_world` `verify()`, mapping errors per `§2.4` Step 12) plus `CINV-3` `payload_utf8` scanning (`§2.4`) before inserting under `(major_power_id, bank_kind)`. Live `memory_envelope` verifies `major_power_id`'s immutable scenario `SideId` against the caller-supplied `SideId`, failing closed with `InvalidBoundary` on unknown power or cross-side mismatch (returning `Ok(Option<&sim_core::MemoryEnvelope>)` for own-side queries; host auth per `§2.7`). |
| `MatchSession::staff_dispatches_for_side` | Filters strictly to caller-supplied `side_id` under `§2.7` host authorization boundary (`CINV-2`). |
| `MatchSession::all_staff_dispatches` / `all_memory_envelopes` | Post-victory cross-side read accessors gated strictly on the `§2.2.5` sealed-victory gate. |
| `MatchSession::observer_view` / `observer_render_slice` | Post-victory observer projections gated strictly on the `§2.2.5` sealed-victory gate. |

#### 2.2.6 Read-Only Keyframed `ReplaySession` API (`RSK-021`, `RSK-034`, `RSK-083`, `RSK-134`)

`ReplaySession` holds immutable `Arc<StaticScenario>`, `match_id`, `match_seed` (`u64`), `initial_state_hash`, verified `turn_records`, retained validated `staff_dispatches` and `memory_envelopes`, **one unified** `max_cache_bytes: u64` LRU cache of `WorldDynamicState` keyframes keyed by `turn_seq: u32` (default `DEFAULT_REPLAY_CACHE_BYTES`; baseline checkpoints from saves and Turn 0 alike reside strictly inside this cache — zero unbounded pinned seed vector), `current_turn_seq: u32` (initialized to `0`), and an owned `fog_of_war::ReplayObserverSession`.

* **Constructors:** `ReplaySession::from_save_bytes(scenario, save_bytes, max_cache_bytes)` (validating via `§2.4` `SaveContainer` steps 1–13) and `ReplaySession::from_completed_session(session, max_cache_bytes)` (gated strictly on the `§2.2.5` sealed-victory gate and asserting all dispatches satisfy `turn_seq <= current_turn_seq`, else `InvalidBoundary`). Both perform **non-evicting baseline seeding** into the unified LRU cache: iterate `turn_seq == 0`, latest `header.turn_seq` (deduplicated when `latest == 0`), then remaining retained checkpoints in descending `turn_seq` order; admit an entry strictly when `cached_bytes.checked_add(entry_bytes) <= Some(max_cache_bytes)` (skipping non-fitting entries and continuing the scan); and assign initial monotonic `u64` recency in reverse priority order so admitted endpoints hold the highest recency (`latest` highest, then `0`, then remaining admitted checkpoints from highest to lowest `turn_seq`). Both initialize cursor at `0` via `fog_of_war::ReplayObserverSession::from_replay_snapshot` and start `ReplayCacheStats` at `hits = 0`, `misses = 0`.
* **No mutation APIs:** Zero `apply_action`, `end_turn`, or `&mut WorldState` methods.
* **Sole `ReplayObserverSession` Minting (`RSK-134`):** `ReplaySession` is the architectural/review-enforced sole caller of `fog_of_war::ReplayObserverSession::from_replay_snapshot` / `load_replay_snapshot` across `wasm_bridge` and hosts (note: Rust module privacy cannot restrict downstream callers of an upstream public type).
* **Action-Only Deterministic Jumping (`jump_to_turn(turn_seq)`):** Any error leaves `current_turn_seq`, `cache_stats()`, LRU recency, cache contents, and the owned observer snapshot unchanged.
  1. Validates `turn_seq <= latest_turn_seq` (else `ReplayTurnOutOfRange`). If `turn_seq == current_turn_seq`, returns `Ok(())` without mutating stats, recency, cache, or observer.
  2. Performs a read-only cache lookup: checks exact target hit; otherwise selects the highest cached LRU keyframe with `key_turn_seq <= turn_seq`, or on miss below all cached entries (or oversized genesis) regenerates Turn 0 deterministically from `StaticScenario` + `match_seed` via `TurnEngine::from_static_scenario` — preventing eviction livelock if genesis alone exceeds `max_cache_bytes`.
  3. On miss (partial or full replay), replays `turn_records[key_turn_seq..turn_seq]` strictly via `turn_engine::replay_steps`, asserting pre-turn `(campaign_turn, active_side, active_power)` equality per replayed record (`InvalidBoundary` on mismatch) and every intermediate `post_state_hash` (`StateHashMismatch` on divergence). Never invokes `standard_ai`, `tactical_executor`, or `llm_orchestrator`.
  4. On miss, measures the reconstructed target `WorldDynamicState` canonical JSON size via a zero-allocation `std::io::Write` byte-counting sink (no throwaway JSON buffer allocation; target-only admission, never caching intermediate replayed turns).
  5. Swaps the target snapshot into the owned `fog_of_war::ReplayObserverSession` via `load_replay_snapshot`, mapping `FowErrorCode::IntegerOverflow -> IntegerOverflow`, `FowErrorCode::ScenarioMismatch -> ScenarioMismatch`, and other `FowError -> EngineError`.
  6. **Final infallible commit:** touches monotonic `u64` LRU recency (`turn_seq` on exact hit; `key_turn_seq` if cached on partial replay), increments `hits` (exact hit) or `misses` (partial/full replay), on miss inserts only target `turn_seq` and evicts least-recently-used entries by monotonic `u64` recency (including Turn 0 if needed) strictly while `cached_bytes > max_cache_bytes` when `entry_bytes <= max_cache_bytes` (if a single entry alone exceeds `max_cache_bytes`, skips caching without evicting existing entries), and updates `current_turn_seq = turn_seq`.
* **Stepping, Stats & Read-Only Accessors:**
  * `step_forward()` / `step_backward()` delegate to `jump_to_turn`; stepping past `latest_turn_seq` or below `0` returns `ReplayTurnOutOfRange`.
  * `cache_stats()` returns `ReplayCacheStats` with checked `u64`/`u32` fields (`entries: u32`, `cached_bytes: u64`, `max_cache_bytes: u64`, `hits: u64`, `misses: u64`).
  * Match-level metadata forwarders: `match_id()`, `match_seed()` (canonical `u64`, matching `MatchSession::new` and `TurnEngine::from_static_scenario`; `SaveHeader::match_seed` carries the 16-char lowercase hex wire string per `§2.2.2`), `role_topology()`, `latest_turn_seq()`.
  * Cursor-relative snapshot forwarders: `turn()`, `active_side()`, `active_power()`, `victor()` (reflects the snapshot at `current_turn_seq`, not `header.victor`), `current_turn_seq()`, `state_hash()`.
  * Cross-side replay inspection: `staff_dispatches()`, `staff_dispatches_for_side(side_id)`, `memory_envelopes()`, `memory_envelope(major_power_id, bank_kind)`.
  * Projections: `observer_view()`, `observer_render_slice(viewport)`, `fow_view(side)`, `render_slice(side, viewport)`.

### 2.3 Checkpoint Retention Policy (Authoritative)

Always retain `turn_seq == 0` (genesis) and the latest `turn_seq`, in strictly ascending order. While `checkpoints.len() > MAX_RETAINED_CHECKPOINTS` (`16`), evict the single interior index `i` (`1..checkpoints.len() - 1`) minimizing `checkpoints[i + 1].turn_seq - checkpoints[i - 1].turn_seq`; break ties by evicting the smallest `checkpoints[i].turn_seq`. This closed-form deterministic rule keeps checkpoint count `<= 16`, yields identical save digests across platforms, and preserves sparse coverage across 750-turn campaigns (`§4.3.1`).

### 2.4 Error Taxonomy, `CINV-3` Scanner & Validation Precedence

All `MatchProtocolError` values are closed and strictly non-reflecting (static user-safe `&'static str` templates; never embed untrusted identifiers, payloads, or credentials). Typed `fog_of_war` errors pass through on live `MatchSession` action/validation methods, and `MatchSession::victory_points()` maps `TurnEngineError` per `§2.2.5`.

| Type | Variants / Fields | Meaning |
| :--- | :--- | :--- |
| `MatchProtocolErrorCode` | `InvalidFormat`, `IncompatibleVersion`, `ScenarioMismatch`, `MatchMismatch`, `HashChainCorrupted`, `StateHashMismatch`, `MemoryDigestMismatch`, `CredentialRejected`, `UnknownTurn`, `ReplayTurnOutOfRange`, `IdempotencyConflict`, `InvalidBoundary`, `SessionPoisoned`, `SerializationError`, `CompressionError`, `EngineError`, `IntegerOverflow` | Closed 17-variant taxonomy covering framing, exact-match version checks, integrity/digest mismatches, `CINV-3` rejections, cursor/boundary/poison guards, idempotency conflicts, codec/engine failures, and overflow. |
| `MatchProtocolError` | `{ code: MatchProtocolErrorCode, message: &'static str }` | Public error returned across fallible `match_protocol` framing, persistence, replay, and metadata APIs. |

**`CINV-3` Credential/URL Scanner (Authoritative):** Runs across `match_id`, `idempotency_key` (including every historical `CommittedTurnRecord`), `StaffDispatchRecord`, `DispatchProvenance`, raw header/body/bundle JSON, and `sim_core::MemoryEnvelope::payload_utf8` on both writes and loads.
* **Streaming zero-DOM raw-JSON scanner:** All raw-JSON key, header-version, and JSON `payload_utf8` scans (`SaveHeader`, `SaveBody`, `PbemTurnBundle`, `MemoryEnvelope::payload_utf8`) use a stateless streaming zero-DOM `serde::de::Visitor` over `serde_json::Deserializer` (`O(nesting_depth)` extra memory, inspecting every duplicate JSON object key occurrence without last-key-wins shadowing). For `SaveHeader`, `SaveBody`, and `PbemTurnBundle`, malformed UTF-8 or malformed JSON falls through to strict parse (`SerializationError`).
* **Recursive key pass (before typed `deny_unknown_fields` deserialization):** Walks all nested objects and arrays; normalizes each key by ASCII-lowercasing and stripping `_` and `-` before exact-matching against one canonical forbidden set (`apikey`, `apikeyenv`, `xapikey`, `xgoogapikey`, `authorization`, `proxyauth`, `bearer`, `password`, `passwd`, `secret`, `accesstoken`, `refreshtoken`, `authtoken`, `clientsecret`, `privatekey`, `baseurl`, `endpointurl`, `proxyurl`, `extraheaders`) — returning `CredentialRejected` and preserving allowlisted `input_tokens`, `output_tokens`, and `cached_input_tokens`.
* **String-value pass & strict `MemoryEnvelope::payload_utf8` JSON parsing:** `MemoryEnvelope::payload_utf8` must parse as a single complete UTF-8 JSON value within `serde_json`'s default depth limit (`128`), enforcing `Deserializer::end()` (rejecting trailing tokens), recording `CredentialRejected` on an explicit visitor state flag rather than via `serde_json::Error`, and failing closed with `SerializationError` on malformed, trailing-token, or over-deep JSON (no raw-text fallback). Both the recursive streaming key pass and the string-value pass run over every decoded JSON string value (catching JSON escapes such as `\/` and `\u002d`). Rejects, case-insensitively, URL schemes (`http://`, `https://`, `ws://`, `wss://`), query secrets (`?key=`, `&key=`, `?token=`, `&token=`, `?api_key=`, `&api_key=`, `?api-key=`, `&api-key=`, `?access_token=`, `&access_token=`), auth headers (`authorization:`, `bearer `, `api-key:`, `x-api-key:`, `x-goog-api-key:`), and boundary-anchored API-key prefixes (`sk-`, `AIza`, `ghp_` preceded by start-of-string, whitespace, or non-alphanumeric punctuation), plus `userinfo@` URL-authority syntax (`://[^/\s]*@` or `//[^/\s]*@`). Benign WWII prose (`"task-force"`, `"Kursk-Orel"`, `"authorized"`, `"secret orders"`, `"token resistance"`) passes cleanly.

**Ordered Error Precedence (Authoritative):**

* **`SaveContainer` decode** (`inspect_save_header` runs steps 1–4):

| Step | Check | Error Code | Notes |
| :---: | :--- | :--- | :--- |
| 1 | Minimum framing (`>= 9 B`), magic, format byte, `header_len <= MAX_SAVE_HEADER_BYTES`, slice bounds | `InvalidFormat` | — |
| 2 | Streaming recursive raw-JSON header key scan | `CredentialRejected` | Uses scanner intro fallthrough rule. |
| 3 | Streaming raw-JSON header version fields | `IncompatibleVersion` | Checks `memory_schema_version` strictly when `memory_envelope_count > 0`; runs before `deny_unknown_fields`. |
| 4 | Strict `SaveHeader` parse; identifier/16-hex `match_seed` grammars & `§2.2.2` `SaveHeader` `O(1)` self-consistency checks; string-value scan | `SerializationError` / `InvalidFormat` / `CredentialRejected` | Typed `sim_core` digests (`ScenarioBundleHash`, `WorldStateHash`, `DigestHex`) fail malformed hex as `SerializationError`; string-typed fields and `§2.2.2` `O(1)` checks (including `retained_dispatch_count == 0` when `turn_seq == 0` and non-null `memory_schema_version` when `memory_envelope_count == 0`) fail as `InvalidFormat`. |
| 5 | `body_sha256` over raw compressed body | `HashChainCorrupted` | Verified before decompression. |
| 6 | Raw DEFLATE decode | `CompressionError` | `Take` cap `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` and `decoder.total_in() == compressed_body.len() as u64`. |
| 7 | Streaming recursive raw-JSON body key scan | `CredentialRejected` | Uses scanner intro fallthrough rule. |
| 8 | Strict `SaveBody` parse | `SerializationError` | Parses `memory_envelopes` via a crate-internal (non-public) strict-schema `#[serde(deny_unknown_fields)]` unverified mirror matching `sim_core::MemoryEnvelope`'s 7 fields (preserving syntax/unknown-field checks without eagerly running `MemoryEnvelope::verify()`); drops Step 6's decompressed JSON buffer immediately after Step 8 completes. |
| 9 | `scenario_bundle_hash` & `SaveHeader`-vs-`SaveBody` cross-checks | `ScenarioMismatch` / `InvalidFormat` | `ScenarioMismatch` on bundle hash mismatch. `InvalidFormat` if any fails: `turn_records.len() == header.turn_seq`; `turn_records.last().map(\|r\| &r.idempotency_key) == header.idempotency_key.as_ref()`; `checkpoints.len() == header.retained_checkpoint_count`; strictly ascending `checkpoints` containing `0` and `header.turn_seq`; `staff_dispatches.len() == header.retained_dispatch_count`; `memory_envelopes.len() == header.memory_envelope_count`; `latest_state_hash` matches final checkpoint's `state_hash`; `latest_chain_hash` matches `turn_records.last().chain_hash` (or genesis `chain_hash` at `turn_seq == 0`). Version checks live strictly in Steps 3 & 12. |
| 10 | Turn-0 genesis anchor, retained checkpoints & `header.victor` cross-check | `StateHashMismatch` / `InvalidFormat` / `InvalidBoundary` | Compute `TurnEngine::from_static_scenario(scenario, match_seed)?.state_hash()` (`O(1)` relative to turn count `T`) == `header.initial_state_hash` (`StateHashMismatch`); validate every retained checkpoint via `WorldState::from_checkpoint` (`compute_hash() == state_hash == expected_hash`, matching `match_seed`; `StateHashMismatch` / `InvalidFormat`); assert `latest_checkpoint_world.turn_meta().victor == header.victor` (`InvalidFormat`); assert `world.turn_meta().combat_support.is_none()`, `world.turn_meta().victor.is_none()` on all interior checkpoints (`c.turn_seq < header.turn_seq`), `!active_power.capitulated` on every checkpoint where `world.turn_meta().victor.is_none()`, and non-decreasing `campaign_turn` and `action_seq` across retained checkpoints (`InvalidBoundary`). |
| 11 | Structural & cryptographic `turn_records` validation (contiguous 1-based `1..=header.turn_seq`, `InvalidFormat`; no `O(T)` `replay_steps`) | `InvalidBoundary` / `InvalidFormat` / `CredentialRejected` / `HashChainCorrupted` / `StateHashMismatch` | Replay execution runs only in `import_turn_bundle` and lazy `ReplaySession::jump_to_turn`. Checks: contiguous 1-based `1..=header.turn_seq` (`InvalidFormat`); non-empty `steps`, zero interior `EndTurn`, trailing `ProtocolReplayStep::EndTurn` on every record `< header.turn_seq` and on `turn_seq == header.turn_seq` whenever `latest_checkpoint_world.turn_meta().victor.is_none()` (equal to `header.victor.is_none()` per Step 10), `campaign_turn >= 1`, non-decreasing `campaign_turn` across `turn_records`, `active_power` present in `StaticScenario` with immutable side matching `active_side`, checkpoint-aligned pre-turn metadata (`cp.turn_seq < header.turn_seq` -> record `cp.turn_seq + 1`'s `(campaign_turn, active_side, active_power)` matches `cp`'s `turn_meta()`) (`InvalidBoundary`); `idempotency_key` grammar/byte-cap (`InvalidFormat`) and `CINV-3` string-value scan (`CredentialRejected`) on every record (`1..=header.turn_seq`); `chain_hash` (`HashChainCorrupted` / `StateHashMismatch`). |
| 12 | `memory_envelopes` ordering, single-pass verification & `payload_utf8` scan | `InvalidFormat` / `MemoryDigestMismatch` / `IncompatibleVersion` / `InvalidBoundary` / `CredentialRejected` / `SerializationError` | Canonical sort/uniqueness (`InvalidFormat`); construct `sim_core::MemoryEnvelope` directly from Step 8 mirror's 7 public fields (zero re-serialization) and call `envelope.verify_for_world(latest_checkpoint_world, &envelope.major_power_id, envelope.bank_kind)` once (at `header.turn_seq`; mapping `DigestMismatch -> MemoryDigestMismatch`, `VersionMismatch -> IncompatibleVersion`, `PayloadTooLarge -> InvalidFormat`, owner/future-turn errors -> `InvalidBoundary`); strict complete single-value JSON `payload_utf8` `CINV-3` scan per scanner rules above (`CredentialRejected` / `SerializationError`). |
| 13 | `staff_dispatches` bounds, sequence, attribution & scan | `InvalidFormat` / `InvalidBoundary` / `CredentialRejected` | Enforces `§2.2.2` shared `StaffDispatchRecord` rules (`1 <= turn_seq <= header.turn_seq`, `campaign_turn == turn_records[turn_seq - 1].campaign_turn`, turn-owner attribution against `turn_records[turn_seq - 1]`), monotonic `sequence: u32`, `<= MAX_RETAINED_STAFF_DISPATCHES`, metadata byte caps (`InvalidFormat`), and `CINV-3` scan (`CredentialRejected`). |

* **`import_turn_bundle`:**

| Step | Check | Error Code | Notes |
| :---: | :--- | :--- | :--- |
| 1 | `!is_poisoned()` | `SessionPoisoned` | Only poison is checked ahead of Step 6 so duplicate bundles resolve idempotently mid-turn and post-victory. |
| 2 | JSON decode (`decode_turn_bundle_json`) | `InvalidFormat` / `CredentialRejected` / `IncompatibleVersion` / `SerializationError` | Skipped for already-deserialized in-memory `PbemTurnBundle` inputs (no binary `PbemTurnBundle` format exists). Order: `<= MAX_PBEM_BUNDLE_BYTES` pre-parse (`InvalidFormat`) -> streaming recursive raw-JSON key scan (`CredentialRejected`) -> streaming raw-JSON version fields (`IncompatibleVersion`) -> strict parse (`SerializationError`) -> `match_id`/`idempotency_key` grammar & byte caps (`InvalidFormat`) and `CINV-3` string-value scan (`CredentialRejected`). |
| 3 | Exact versions, `scenario_bundle_hash`, `match_id` & in-memory identifier/scan checks | `IncompatibleVersion` / `ScenarioMismatch` / `MatchMismatch` / `InvalidFormat` / `CredentialRejected` | Versions (`IncompatibleVersion`), `scenario_bundle_hash` (`ScenarioMismatch`), `match_id` equality (`MatchMismatch`); already-deserialized in-memory `PbemTurnBundle` inputs also run `match_id`/`idempotency_key` grammar/byte caps (`InvalidFormat`) and `CINV-3` string-value scan (`CredentialRejected`). |
| 4 | Non-empty `steps`, zero interior `EndTurn` | `InvalidBoundary` | — |
| 5 | Recompute `chain_hash` over `header` + `steps` | `HashChainCorrupted` | Runs *before* idempotency and replay. |
| 6 | `turn_seq` bounds & duplicate idempotency | `InvalidBoundary` / `IdempotencyConflict` / `IntegerOverflow` | `turn_seq == 0` (`InvalidBoundary`); duplicate `turn_seq <= current_turn_seq` matching all header fields (including `campaign_turn`, `active_side`, `active_power`, `idempotency_key`, `prev_chain_hash`, `chain_hash`, `prev_state_hash`, `post_state_hash`) + exact `steps` returns `AlreadyApplied`, else `IdempotencyConflict`; `current_turn_seq.checked_add(1)` overflow (`IntegerOverflow`); `turn_seq > current_turn_seq + 1` (`InvalidBoundary`). |
| 7 | Next-turn branch (`turn_seq == current_turn_seq + 1`) preconditions | `InvalidBoundary` / `HashChainCorrupted` / `StateHashMismatch` | `stage() == TurnStart`, `pending_steps.is_empty()`, `victor().is_none()`, zero unsealed local dispatches (`all(\|d\| d.turn_seq <= current_turn_seq)`), and pre-turn `(campaign_turn, active_side, active_power)` equality against live engine state (`InvalidBoundary`); `prev_chain_hash == latest_chain_hash` (`HashChainCorrupted`); `prev_state_hash == latest_state_hash` (`StateHashMismatch`). |
| 8 | Clean-checkpoint `replay_steps` & `post_state_hash` | `EngineError` / `InvalidBoundary` / `StateHashMismatch` | `InvalidBoundary` on bad terminal-victory omission or post-victory trailing steps; `final_state_hash == bundle.header.post_state_hash` (`StateHashMismatch`). |

### 2.5 System Invariants

| Invariant ID | Rule & Authoritative Reference |
| :--- | :--- |
| **INV-1** | **Deterministic Action-Only Replay & Cross-Target Parity (`CINV-1`):** `SaveContainer`, `PbemTurnBundle`, domain-tagged binary `SHA-256` hash chains (`§2.2.4`), `ReplaySession`, and unified LRU byte accounting (`§2.2.6`) reproduce bit-identical `WorldStateHash` and `chain_hash` across native and `wasm32` without invoking AI or tactical planners. |
| **INV-2** | **Strict Faction Scoping & Replay-Only Pre-Terminal Observer (`CINV-2`):** `MatchSession` keeps `TurnEngine` private (`§2.2.5`); outbound `PbemTurnBundle`s exclude all private faction state (`§2.2.3`); live cross-side dispatch/memory/observer accessors fail closed until sealed victory (`§2.2.5`); `ReplayObserverSession` pre-terminal viewing is restricted architecturally to `ReplaySession` (`§2.2.6`). |
| **INV-3** | **Zero Credentials or Endpoint URLs (`CINV-3`):** Saves, `PBEM` bundles, dispatches, provenance, historical `idempotency_key`s, `MemoryEnvelope::payload_utf8`, and non-reflecting errors satisfy the streaming scanner and byte caps in `§2.4` and `§2.2.1`. |
| **INV-4** | **Exact Version Equality, Strict Parsing & Zero-Mutation Failure (`CINV-4`):** Every wire struct enforces `deny_unknown_fields` and exact v1 version equality (`§2.2.2`, `§2.2.3`); decode/import follow `§2.4` precedence and leave `MatchSession` and `ReplaySession` unchanged on failure. |
| **INV-5** | **Bounded Saves, Verified Memories & TurnStart/Terminal Boundary (`CINV-7`):** Structural bounds (`§2.2.1`), closed-form retention (`§2.3`), direct `sim_core::MemoryEnvelope` verification (`§2.2.2`), mid-turn-victory sealing, and clean-checkpoint recovery (`§2.2.5`) prevent unbounded saves, unverified memories, and deadlocked turns. |
| **INV-6** | **Pure-Rust `wasm32` Hygiene & Frozen Upstream Preservation:** `crates/match_protocol` obeys `§2.1` dependencies, compiles warning-free (`-D warnings`) on native and `wasm32-unknown-unknown`, passes `cargo fmt` and `cargo doc`, and leaves `PROTOCOL_ABI_VERSION`, `xtask check`, all upstream crates, and `packages/**` unchanged. |

### 2.6 External Versions

Pinned to workspace `rust-toolchain.toml` (`1.100.1`, Edition `2024`, `wasm32-unknown-unknown`) and workspace `Cargo.toml` versions consolidated in `§2.1`. Zero external HTTP APIs, SDKs, or models.

### 2.7 Trust Boundaries & Caller Authorization

* **Trusted-Peer v1 Scope:** Inbound `SaveContainer` and `PbemTurnBundle` payloads are parsed and verified per `§2.2` and `§2.4` as untrusted bytes for integrity, framing, and `CINV-3` hygiene; cryptographic sender authentication (Ed25519) is deferred (`§3.3`).
* **Direct Caller Boundary (`wasm_bridge`):** Under the sole-consumer boundary (`§2.1`), live `SideId`-parameterized accessors on `MatchSession` (`staff_dispatches_for_side`, `memory_envelope`, `fow_view`, `render_slice`, `theater_fow_slice`, `turn_event_log`, `combat_reports`) bind caller-supplied `SideId` where `wasm_bridge` enforces active viewer identity (matching `fog_of_war::FowSession::fow_view`); `wasm_bridge` restricts `active_fow_view`, `stage2_validation_view`, and `validate_action` strictly to `active_side_id()`; live turn mutators (`begin_stage2`, `finish_stage2`, `apply_action`, `end_turn`, `seal_terminal_turn`) and `recording_engine_mut` are restricted to the active controller (scoping `recording_engine_mut` to trusted internal executors inside `wasm_bridge`); `set_memory_envelope` (enforcing caller-bound `SideId` check with `InvalidBoundary` on mismatch, symmetric to `memory_envelope` in `§2.2.5`) and `record_staff_dispatch` bind writes to the owning side / active power; and live `export_turn_bundle` is restricted to the local viewer's own turns until sealed victory (`§2.2.5`).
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
| [ ] | `SaveContainer` codec (`SaveHeader` public; `SaveBody`, `RetainedCheckpoint`, and unverified memory-envelope mirror crate-internal (non-public); `CommittedTurnRecord`, `StaffDispatchRecord`, `DispatchProvenance`, direct `sim_core::MemoryEnvelope` persistence) | unit, linter |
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
| **INV-1** | `unit` | `§4.3.1` #1 (domain-tagged `SHA-256` hash chain, action-only replay, Turn-0 anchor), #2 (native vs. `wasm32` parity) |
| **INV-2** | `unit` | `§4.3.1` #1 (private `TurnEngine`, `PBEM` exclusions, side ownership, sealed-victory gating, `ReplayObserverSession`) |
| **INV-3** | `unit` | `§4.3.1` #1 (`CINV-3` streaming key + decoded-string + `payload_utf8` + historical `idempotency_key` scan, WWII prose pass, caps) |
| **INV-4** | `unit` | `§4.3.1` #1 (precedence checks, `IncompatibleVersion` over `SerializationError`, zero-mutation failure) |
| **INV-5** | `unit` | `§4.3.1` #1 (checkpoint bounds/750-turn gap, `from_checkpoint`, `combat_support`, `verify_for_world`, terminal sealing, poisoned recovery) |
| **INV-6** | `linter` | `§4.3.1` #2 (`wasm32` build), #3 (`fmt`/`clippy -D warnings`/`doc`), #4 (`xtask check`, frozen crates) |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native unit & integration tests:** `cargo test -p match_protocol` covering:
   * `ProtocolReplayStep` round-trip JSON encoding (`kind`-tagged empty-object struct variants, `deny_unknown_fields`, zero `serde#2294` failures) and lossless `From`/`Into` conversions with `turn_engine::ReplayStep`;
   * `SaveContainer` round-trip encoding/decoding (`OHSV` frame, `>= 9 B` framing, `O(1)` `inspect_save_header` including `§2.2.2` Step 4 header self-consistency checks and Turn-0 `retained_dispatch_count > 0` returning `InvalidFormat`, outbound `header_json.len() <= MAX_SAVE_HEADER_BYTES` and `body_json.len() <= MAX_SAVE_BODY_UNCOMPRESSED_BYTES` enforcement returning `InvalidFormat`, `body_sha256` before decompression, `MAX_SAVE_HEADER_BYTES`, raw RFC 1951 `DeflateEncoder`/`DeflateDecoder` at `Compression::new(6)`, `MAX_SAVE_BODY_UNCOMPRESSED_BYTES + 1` `Take` cap, `decoder.total_in()` trailing-byte rejection, `Option<T>` explicit-`null` encode / `null`-or-absent decode, typed-digest `SerializationError` vs. string-typed `InvalidFormat`, non-null `memory_schema_version` with `memory_envelope_count == 0` returning `InvalidFormat`, `16`-hex `match_seed`, Step 9 enumerated header-vs-body cross-checks returning `ScenarioMismatch`/`InvalidFormat` only, Turn-0 genesis anchor `TurnEngine::from_static_scenario(scenario, match_seed)?.state_hash() == header.initial_state_hash`, every retained checkpoint validated via `WorldState::from_checkpoint` plus explicit `combat_support.is_none()`, bidirectional `header.victor` vs. `latest_checkpoint_world.turn_meta().victor` mismatch returning `InvalidFormat` including forged `header.victor = Some(...)` omitting trailing `EndTurn`, Step 10 interior-checkpoint invariants (`world.turn_meta().victor.is_none()` for `< header.turn_seq`, `!active_power.capitulated` where `world.turn_meta().victor.is_none()`, non-decreasing `campaign_turn` and `action_seq`), Step 11 structural/cryptographic validation without `O(T)` `replay_steps` (trailing `EndTurn` on all records `< header.turn_seq` and non-terminal `turn_seq == header.turn_seq`, `O(1)`-per-record `campaign_turn >= 1`, non-decreasing `campaign_turn`, `active_power` present in `StaticScenario` matching `active_side`, checkpoint-aligned pre-turn `(campaign_turn, active_side, active_power)` checks), and historical `turn_records[0..N-1].idempotency_key` grammar/cap/`CINV-3` rejections);
   * Exact-match version matrix and raw-JSON precedence (streaming zero-DOM `serde::de::Visitor` catching nested objects/arrays and duplicate-key shadowing without last-key-wins, malformed UTF-8/JSON falling through to `SerializationError`, future-version envelopes with unknown fields returning `IncompatibleVersion`, forbidden keys returning `CredentialRejected` before `deny_unknown_fields`), plus strict `#[serde(deny_unknown_fields)]` rejection on every wire struct;
   * Deterministic checkpoint retention (`§2.3`) capping strictly at `MAX_RETAINED_CHECKPOINTS = 16` (preserving `0` and latest `turn_seq`), including a 750-turn worst-case gap and determinism check; `TurnStart`/sealed-terminal save boundaries (`to_save_bytes` rejects pending steps, poisoned engine, unsealed dispatches, and stale `combat_support`; permits sealed victorious matches); `MatchSession::recover_last_clean_turn` restoring unpoisoned state with discarded unsealed dispatches and `FowTracker` `state_revision` reset to `1`, and rejecting unpoisoned `TurnStart` and mid-turn sessions with `InvalidBoundary` (zero mutation);
   * Sliding-window `StaffDispatchRecord` (`<= 256`, `sim_core::RoleId`/`StageId` slug-only invariants with no `role_topology()` membership rejection, monotonic `sequence: u32`, oldest/lowest-`sequence` FIFO eviction, Cut 7 `DispatchProvenance`, scenario `major_power_id` -> `SideId` check, turn-owner attribution mismatch on both write (`record_staff_dispatch` sealed & open turn) and load (`§2.4` Step 13) returning `InvalidBoundary`, 1-based `1 <= turn_seq <= current_turn_seq + 1` on unsealed write rejecting `0` and sealed-victory rejection of `turn_seq > current_turn_seq` (including Turn-0 instant victory) with `InvalidBoundary`, open-turn `u32::MAX` `checked_add(1)` overflow returning `IntegerOverflow`, `1 <= turn_seq <= header.turn_seq` on load, `campaign_turn >= 1` matching `turn_records[turn_seq - 1].campaign_turn` or open-turn `self.turn()`, poison guard, side filtering, and sealed-victory-gated `all_staff_dispatches` rejecting unsealed mid-turn victory and poisoned sessions);
   * `CINV-3` streaming scanner across `match_id`, `idempotency_key` (including historical `turn_records[0..N-1]` and standalone `encode_turn_bundle_json`/`decode_turn_bundle_json`), dispatches, provenance, raw JSON, and `sim_core::MemoryEnvelope::payload_utf8` on writes and loads (normalizing keys by ASCII-lowercasing and stripping `_`/`-` to catch camelCase/`apiKeyEnv`/`x-api-key`/`x-goog-api-key`; strict complete single-value JSON parsing for `payload_utf8` with depth-129 rejection, trailing-token `Deserializer::end()` rejection, explicit visitor `CredentialRejected` flag never conflated as `SerializationError`, and escaped-secret decoding catching `\/` and `\u002d` with zero raw-text fallback; case-insensitive URL schemes, query secrets including `?api_key=`/`?access_token=`, auth headers including `api-key:`, boundary-anchored `sk-`/`AIza`/`ghp_`, and `userinfo@` URL-authority syntax `://[^/\s]*@` / `//[^/\s]*@`; allowing `input_tokens`/`output_tokens`/`cached_input_tokens` and benign WWII prose `"task-force"`, `"Kursk-Orel"`, `"authorized"`, `"secret orders"`, `"token resistance"`); metadata byte-cap rejections;
   * Direct `Vec<sim_core::MemoryEnvelope>` persistence canonically sorted/unique by `(major_power_id, bank_kind)`, parsed via Step 8 crate-internal (non-public) strict-schema unverified mirror (dropping Step 6's buffer immediately after Step 8, preserving Step 9 `ScenarioMismatch`) and constructed directly from the mirror's 7 public fields at Step 12 for single-pass `verify_for_world` against the latest retained checkpoint at `header.turn_seq` (zero re-serialization, no redundant pre-`verify_for_world` `verify()` in `set_memory_envelope`, explicit error mapping: `DigestMismatch -> MemoryDigestMismatch`, `VersionMismatch -> IncompatibleVersion`, `PayloadTooLarge -> InvalidFormat`, mismatched `SideId`/unknown power/future `turn_updated` `-> InvalidBoundary`), `MAX_MEMORY_PAYLOAD_BYTES`, poison write guard, caller-bound `SideId` mismatch returning `InvalidBoundary` on both `set_memory_envelope` and live `MatchSession::memory_envelope`, and sealed-victory-gated `all_memory_envelopes` rejecting unsealed mid-turn victory and poisoned sessions;
   * `MatchSession` live privacy & recording boundary (zero `engine()`/`engine_mut()`, `recording_engine_mut` appends `Ok` steps, returns `FowErrorCode::StageViolation` on poisoned state and unkeyed `end_turn()`, `FowErrorCode::MatchEnded` on post-victory lock including unsealed mid-turn victory, and `FowErrorCode::ObserverNotAllowed` on `observer_view`/`observer_render_slice` whenever poisoned, unsealed, or non-terminal; typed `fog_of_war` `ValidationErrorCode` preservation and `victory_points()` `TurnEngineError` mapping to `SessionPoisoned`/`InvalidBoundary`/`EngineError`; `seal_terminal_turn` mid-turn-victory sealing without trailing `EndTurn`; `begin_stage2`/`finish_stage2`/`apply_action` returning `ApplyActionError::Engine(StageViolation)` when poisoned and `ApplyActionError::Engine(MatchEnded)` whenever `victor().is_some()` including unsealed mid-turn victory; sealed-victory-gated `observer_view`/`observer_render_slice`; and `state_revision` reset notification on load/import/recovery);
   * `PbemTurnBundle` export/import using domain-tagged binary `SHA-256` hash chains (`"open-hex:match-protocol:chain:v1"`, `0x00`/`0x01`, raw 32-byte digests, `u32_be` scalars, checked `u32::try_from` length prefixes mapping overflow to `IntegerOverflow`, lowercase `"allies"`/`"axis"`): standalone `decode_turn_bundle_json`/`encode_turn_bundle_json` `match_id`/`idempotency_key` grammar/cap/`CINV-3` rejections and symmetric `MAX_PBEM_BUNDLE_BYTES` cap on both decode pre-parse and outbound encode (`InvalidFormat`), peer replay parity, strict private-state exclusions, interior-`EndTurn` rejection, terminal-victory omission acceptance iff final step sets `victor().is_some()`, `chain_hash` verification *before* idempotency and replay, strict duplicate `AlreadyApplied` equality (including `campaign_turn`, `active_side`, `active_power`, `prev_chain_hash`, and `steps`) succeeding both mid-turn and post-victory, `IdempotencyConflict`, Step 1 `SessionPoisoned` vs. Step 7 `TurnStart`/`pending_steps.is_empty()`/`victor().is_none()`, unsealed local dispatch rejection (`turn_seq > current_turn_seq`, `InvalidBoundary`, zero mutation), and pre-turn `(campaign_turn, active_side, active_power)` checks, local dispatch/memory preservation on success, and byte-identical failure rollback;
   * `ReplaySession` constructors (`from_save_bytes`, sealed-victory-gated `from_completed_session` rejecting poisoned with `SessionPoisoned` and unsealed/non-terminal or unsealed dispatches `turn_seq > current_turn_seq` with `InvalidBoundary`), initial `current_turn_seq == 0`, non-evicting endpoint-first baseline seeding under constrained `max_cache_bytes` (`0`, `latest`, descending, skip-and-continue, `latest` > `0` > descending initial recency, zero endpoint self-eviction), unified `max_cache_bytes: u64` LRU eviction (monotonic `u64` recency, Turn-0 regeneration on miss without livelock, target-only admission never caching intermediates while touching base-key recency, single-entry-exceeds-cap pass-through, zero-allocation byte counting, checked `u64`/`u32` `ReplayCacheStats` starting at `0`/`0` with hit/miss/no-op `jump_to_turn(current_turn_seq)` rules), failing-replay `jump_to_turn` zero-mutation atomicity (leaving `current_turn_seq`, `cache_stats()`, LRU recency, cache contents, and observer snapshot unchanged), `load_replay_snapshot` error mapping (`IntegerOverflow`, `ScenarioMismatch`, `EngineError`), `ReplayTurnOutOfRange` zero-mutation boundaries on `step_forward`/`step_backward`/`jump_to_turn`, pre-turn `(campaign_turn, active_side, active_power)` check (`InvalidBoundary`) and hash divergence detection, read-only match-level (`match_id()`, canonical `u64` `match_seed()`, `role_topology()`, `latest_turn_seq()`), cursor-relative (`victor()` at `current_turn_seq`), dispatch/memory accessors, and pre-terminal `fog_of_war::ReplayObserverSession` projection;
   * Non-reflecting static error templates across all 17 `MatchProtocolErrorCode` variants.
2. **WebAssembly parity:** `cargo test --target wasm32-unknown-unknown -p match_protocol` asserting bit-identical `SaveContainer` round-trip, `PbemTurnBundle` export/import, domain-tagged `chain_hash`, `WorldStateHash`, and constrained-budget non-evicting endpoint-first / target-only unified LRU eviction parity against pinned native digests.
3. **Static lint, formatting & docs:** `cargo fmt --all -- --check`, `cargo clippy -p match_protocol --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings`, `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`.
4. **Workspace & contract preservation:** Full workspace `cargo test` across `default-members`, `cargo run -p xtask -- check` (unchanged `PROTOCOL_ABI_VERSION` and generated output), and zero edits to upstream crates or `packages/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
