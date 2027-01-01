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

`crates/match_protocol` is the pure-Rust, transport-agnostic match session, portable save-container, relay-ready play-by-email (`PBEM`) delta turn-bundle, hash-chain integrity, and read-only LRU-keyframed replay subsystem for `open-hex`. It sits immediately above `turn_engine` (`crates/turn_engine`) and exposes opaque binary/JSON envelopes alongside serializable header structs designed for `wasm_bridge` (Cut 14), `standard_ai` / CLI orchestration, and `web_client` (Cut 16), while keeping all file-system and `IndexedDB` `StorageAdapter` I/O strictly inside TypeScript `packages/`.

`match_protocol` owns no gameplay rules, Fog-of-War projection filters, AI planners, WebAssembly bindings, or disk/network I/O. It persists and verifies exact-match versioned match artifacts referencing static scenarios strictly by `scenario_bundle_hash`, records explicit `EndTurn` and Stage 2 bracket steps in action-only replay streams, and solely mints the read-only `fog_of_war::ReplayObserverSession` handle that unlocks pre-terminal observer projection during replay viewing.

### 1.2 Problem Statement

With `turn_engine` complete, `open-hex` can execute deterministic multi-domain turns and replay raw `ReplayStep` slices in memory, but lacks a durable, portable, verifiable session protocol:

1. No portable exact-match versioned save format stores bounded `TurnStart` checkpoints, compressed action history, hash-chain links, sliding-window staff dispatches, and digest-verified faction-scoped `MemoryEnvelope` records without bloating memory or risking `CINV-3` credential leaks.
2. No relay-ready single-turn delta `PBEM` bundle separates shareable turn actions from private faction memories, staff dispatches, and local checkpoints while supporting idempotent re-import and accidental-corruption / divergence detection among trusted peers.
3. No transport-agnostic live `MatchSession` enforces `TurnStart`-only checkpoint boundaries (`DEC-098` boundary rule) and zero-mutation validation of untrusted inbound bundles before committing state.
4. No read-only `ReplaySession` bounds `WorldDynamicState` keyframe RAM for WebAssembly while solely minting `fog_of_war::ReplayObserverSession` for pre-terminal replay observation (`RSK-134`).

### 1.3 Measurable Goals

| Goal ID | Measurable Objective |
| :--- | :--- |
| **G-1** | Deliver pure-Rust `crates/match_protocol` compiling cleanly on native Rust and `wasm32-unknown-unknown` using zero C `-sys` dependencies (`flate2` with `default-features = false` and `miniz_oxide`), zero `HashMap`/`HashSet`, zero floating-point math, and zero `StorageAdapter` I/O. |
| **G-2** | Deliver framed, compressed `SaveContainer` encoding/decoding with `O(1)` uncompressed header inspection (`SaveHeader`), `body_sha256` verification, bounded `TurnStart`-only checkpoints (latest + logarithmic sparse history), sliding-window faction-scoped staff dispatches, compact binary-compressed action history and hash chains, and raw-byte digest-verified faction-scoped `sim_core::MemoryEnvelope` slots. |
| **G-3** | Deliver relay-ready single-turn delta `PbemTurnBundle` export/import with `match_id`, `turn_seq`, and `idempotency_key` headers, hash-chain links, strict exclusion of `memory_schema_version`, staff dispatches, agent memories, and checkpoints, idempotent duplicate re-import handling, and zero-mutation fail-closed rejection on divergence or corruption. |
| **G-4** | Enforce exact version equality in v1 across `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, and (strictly on save containers carrying memory envelopes) `memory_schema_version`, strict `#[serde(deny_unknown_fields)]` on every wire/metadata struct, and deterministic rejection of embedded URL/credential fields. |
| **G-5** | Deliver `MatchSession` wrapping `TurnEngine` with `TurnStart`-only checkpoint capture, committed step/turn recording (explicitly preserving `BeginStage2`, `FinishStage2`, `Action(TurnAction)`, and `EndTurn`), accidental-corruption hash chains, and atomic PBEM bundle import via clean-checkpoint replay verification. |
| **G-6** | Deliver strictly read-only `ReplaySession` with deterministic LRU `WorldDynamicState` keyframe caching bounded by an explicit byte ceiling (identical eviction on native and `wasm32`), pure action-only stepping/jump-to-turn via `turn_engine::replay_steps`, and sole minting of `fog_of_war::ReplayObserverSession` for pre-terminal observer viewing. |
| **G-7** | Enforce a closed, strictly non-reflecting error taxonomy (`MatchProtocolError`, `MatchProtocolErrorCode`) and constrain the `wasm_bridge`-facing API strictly to opaque binary/JSON envelopes plus serializable header structs without modifying upstream crates or `PROTOCOL_ABI_VERSION`. |

### 1.4 References & Terminology

* **Architecture Brief:** All `CINV-*` core invariants and `RSK-*` finding IDs resolve to `docs/openspec/architecture_brief.md`:
  * `CINV-1`: Bit-identical deterministic `sim_core::WorldStateHash` across native, `wasm32`, and action-only replay without invoking AI or tactical planners.
  * `CINV-2`: Strict Fog-of-War isolation; zero unspotted enemy ground truth, `action_seq`, hidden opponent stockpiles/plans, or opposing-faction LLM text exposed to live players or outbound `PBEM` bundles.
  * `CINV-3`: Zero credentials, API keys, tokens, or `baseUrl` values persisted or reflected in saves, `PBEM` bundles, provenance records, or errors.
  * `CINV-4`: Zero-mutation fail-closed rejection of invalid, mismatched, corrupted, or unknown-field inputs, and forward-only committed execution.
  * `CINV-7`: Strict faction scoping, deterministic bounded memory retention, and accurate context handoff across turns via `MemoryEnvelope` persistence.
* **Acronyms:** `LRU` (least-recently-used), `PBEM` (play-by-email), `SHA-256` (Secure Hash Algorithm 256-bit), `UTF-8` (8-bit Unicode Transformation Format), `WASM` (WebAssembly).
* **Upstream Constants (frozen, exact-match in v1):** `scenario_schema::SCHEMA_VERSION` (`"1.0"`), `scenario_schema::RULESET_VERSION` (`"1.0"`), `scenario_schema::CANONICAL_HASH_VERSION` (`"1.0"`), `sim_core::MEMORY_SCHEMA_VERSION` (`"1.0"`), `sim_core::MAX_MEMORY_PAYLOAD_BYTES` (`4_194_304` bytes), and `match_protocol::PROTOCOL_VERSION` (`"1.0"`).
* **Upstream Crate Boundaries:** Existing frozen crates are `scenario_schema`, `sim_core`, `fog_of_war`, `ground_and_supply`, `tactical_executor`, `economy_and_production`, `campaign_and_events`, `naval_and_air_ops`, `turn_engine`, `europe_atlantic_harness`, and `xtask`; planned downstream consumers are `wasm_bridge`, `web_client`, and `llm_orchestrator` CLI integration.

---

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    callers["Callers: wasm_bridge, CLI, web_client (StorageAdapter in packages/)"]
    session["MatchSession (Live Owner, Checkpoints, Chain, PBEM)"]
    replay["ReplaySession (Read-Only, LRU Keyframes, ReplayObserverSession)"]
    codec["Framed Envelopes: SaveContainer (OHSV) & PbemTurnBundle (JSON/Bytes)"]
    engine["turn_engine::TurnEngine & replay_steps"]
    fow["fog_of_war::ReplayObserverSession & SimulationEngine"]
    core["sim_core (WorldDynamicState, MemoryEnvelope, WorldStateHash)"]

    callers --> session
    callers --> replay
    callers --> codec
    session --> codec
    session --> engine
    replay --> codec
    replay --> engine
    replay --> fow
    engine --> fow
    fow --> core
    codec --> core
```

**Crate Placement & Dependencies:**
* Workspace crate path: `crates/match_protocol` (added to root `Cargo.toml` `members` and `default-members`).
* Production dependencies: `sim_core`, `fog_of_war`, `turn_engine`, `serde`, `serde_json`, `flate2` (with `default-features = false`, `features = ["miniz_oxide"]` — pure-Rust zero-C-`-sys` compression for `wasm32` per `RSK-085`), `sha2`, `thiserror`. Zero WASM bindings, zero codegen features (`schemars`/`ts-rs`), zero `HashMap`/`HashSet`, zero floating-point math, zero filesystem/network/clock imports, and zero edits to existing frozen upstream crates or `packages/**` (`RSK-037`, `RSK-123`).
* Development-only dependencies: `scenario_schema`, `wasm-bindgen`, and `wasm-bindgen-test` (under `wasm32-unknown-unknown` dev-dependencies).
* **`wasm_bridge` Surface Constraint (`RSK-125`):** Public API exports strictly opaque encoded byte/JSON envelopes, header structs, DTO metadata structs, `MatchSession`, and `ReplaySession` (zero raw mutable `WorldState` leaks or internal engine handles outside explicit Turn-1/checkpoint boundaries).

### 2.2 Public Interface & Data Models

#### 2.2.1 Version Constants & Structural Bounds

| Constant | Value | Purpose |
| :--- | :--- | :--- |
| `PROTOCOL_VERSION` | `"1.0"` | Exact v1 protocol version required on both save containers and `PBEM` turn bundles (`RSK-077`). |
| `SAVE_CONTAINER_MAGIC` | `"OHSV"` (4 ASCII bytes) | Magic prefix identifying framed portable save containers. |
| `SAVE_FORMAT_VERSION` | `1` (`u8`) | Binary framing version byte preceding header length. |
| `MAX_RETAINED_CHECKPOINTS` | `16` | Hard cap on `TurnStart` checkpoints stored in `SaveBody` (latest plus logarithmic sparse history; `RSK-056`). |
| `MAX_RETAINED_STAFF_DISPATCHES` | `256` | Sliding-window cap on retained staff dispatch records inside `SaveBody` (`RSK-021`, `RSK-056`). |
| `MAX_DISPATCH_TEXT_BYTES` | `16_384` | Per-record UTF-8 byte cap on `StaffDispatchRecord::summary_text`. |
| `DEFAULT_REPLAY_CACHE_BYTES` | `16_777_216` (`16 MiB`) | Default WebAssembly RAM byte ceiling for `ReplaySession`'s LRU `WorldDynamicState` keyframe cache (`RSK-083`). |
| `MAX_SAVE_HEADER_BYTES` | `65_536` (`64 KiB`) | Pre-allocation ceiling on the uncompressed JSON `SaveHeader` frame. |

*(Consistent with `RSK-103`, no adversarial decompressed save-bomb cap is required beyond trusted-peer framing checks and the `SaveHeader` allocation ceiling.)*

#### 2.2.2 Framed Portable Save Container (`SaveContainer`)

A `SaveContainer` encodes as a binary frame: `SAVE_CONTAINER_MAGIC` (`4` bytes) + `SAVE_FORMAT_VERSION` (`1` byte) + `header_len_le` (`4` bytes little-endian `u32`, `<= MAX_SAVE_HEADER_BYTES`) + uncompressed UTF-8 JSON `SaveHeader` + `flate2` (`miniz_oxide`) deflate-compressed UTF-8 JSON `SaveBody`. Decoding verifies magic, format byte, exact trailing-byte absence, header length bound, exact version headers, `body_sha256` over compressed body bytes, and strict `#[serde(deny_unknown_fields)]` on every nested metadata struct (`RSK-056`, `RSK-077`). Scenarios are referenced solely by `scenario_bundle_hash`, never embedded (`REV-075`).

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`SaveHeader`** | Uncompressed `O(1)`-inspectable metadata envelope: `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, `memory_schema_version` (all exact-match strings per §1.4), `scenario_bundle_hash: DigestHex`, `match_id: String` (canonical non-empty slug), `match_seed: u64`, `turn_seq: u32` (count of committed completed power turns, `0` before first `end_turn`), `idempotency_key: String` (non-empty token identifying the latest envelope), `initial_state_hash: WorldStateHash`, `latest_state_hash: WorldStateHash`, `latest_chain_hash: DigestHex`, `body_sha256: DigestHex` (SHA-256 of the compressed `SaveBody` bytes), `retained_checkpoint_count: u32`, `retained_dispatch_count: u32`, `memory_envelope_count: u32`, `victor: Option<PlayableSide>`. |
| **`SaveBody`** | Compressed payload containing: `turn_records: Vec<CommittedTurnRecord>`, `checkpoints: Vec<RetainedCheckpoint>`, `staff_dispatches: Vec<StaffDispatchRecord>`, `memory_envelopes: Vec<StoredMemoryEnvelope>`. |
| **`CommittedTurnRecord`** | One completed power turn (or in-progress open turn prefix strictly excluded from checkpoint keys): `turn_seq: u32`, `campaign_turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `idempotency_key: String`, `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: DigestHex`, `chain_hash: DigestHex`, `steps: Vec<turn_engine::ReplayStep>` (explicitly recording `BeginStage2`, `FinishStage2`, `Action(TurnAction)`, and `EndTurn` per `RSK-133`). |
| **`RetainedCheckpoint`** | Bounded snapshot captured strictly at a `TurnStart` power-turn boundary (`turn_seq: u32`, `state_hash: WorldStateHash`, `dynamic_state: sim_core::WorldDynamicState`), keeping the latest `TurnStart` checkpoint plus logarithmically spaced earlier boundaries up to `MAX_RETAINED_CHECKPOINTS` (`16`). |
| **`StaffDispatchRecord`** | Sliding-window non-secret dispatch & provenance entry (`sequence: u64`, `turn_seq: u32`, `campaign_turn: u32`, `side_id: SideId`, `major_power_id: MajorPowerId`, `role_id: String`, `stage_id: String`, `summary_text: String`, `provenance: DispatchProvenance`). Oldest entries evict when exceeding `MAX_RETAINED_STAFF_DISPATCHES` (`256`). Full-log export inside save containers is prohibited (`RSK-021`, `RSK-056`). |
| **`DispatchProvenance`** | Non-secret execution metadata (`model_id: String`, `prompt_version: String`, `input_tokens: u32`, `output_tokens: u32`, `fallback_used: bool`, `fallback_cause: Option<String>`). Strictly rejects any field or value resembling credentials or `baseUrl` (`CINV-3`). |
| **`StoredMemoryEnvelope`** | Owning-faction slot (`side_id: SideId`, `major_power_id: MajorPowerId`, `bank_kind: sim_core::MemoryBankKind`, `raw_json_utf8: String`, `raw_sha256: DigestHex`). On decode, `raw_sha256` is verified over `raw_json_utf8.as_bytes()` **before** typed `sim_core::MemoryEnvelope` deserialization (which itself enforces `MEMORY_SCHEMA_VERSION` and `payload_digest` per `RSK-049`, `RSK-077`). Slot keys `(side_id, major_power_id, bank_kind)` must be unique and match the inner envelope's `side_id`, `major_power_id`, and `bank_kind`. |

*(Unordered/unknown fields, duplicate memory slots, duplicate `turn_seq` entries, non-canonical `DigestHex` strings, and credential/URL tokens inside metadata or provenance fail closed per §2.4.)*

#### 2.2.3 Relay-Ready Delta `PBEM` Turn Bundle (`PbemTurnBundle`)

A `PbemTurnBundle` carries strictly one committed power turn's action delta and hash-chain link for trusted-peer turn exchange (`RSK-002`, `RSK-015`, `RSK-021`, `RSK-133`), encoded as strict UTF-8 JSON (`#[serde(deny_unknown_fields)]`):

| Struct / Field | Type & Rule |
| :--- | :--- |
| **`PbemTurnBundleHeader`** | `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version` (exact match; **strictly NO `memory_schema_version`**), `scenario_bundle_hash: DigestHex`, `match_id: String`, `turn_seq: u32` (1-based completed power turn index), `idempotency_key: String`, `prev_state_hash: WorldStateHash`, `post_state_hash: WorldStateHash`, `prev_chain_hash: DigestHex`, `chain_hash: DigestHex`. |
| **`PbemTurnBundle`** | `{ header: PbemTurnBundleHeader, steps: Vec<turn_engine::ReplayStep> }`. Strictly zero staff dispatches, zero agent memories, zero provenance records, zero checkpoints, and zero `baseUrl`/credential fields (`CINV-2`, `CINV-3`). |

* **Trusted-peer scope:** Hash chains detect accidental corruption, truncation, reordering, and replay divergence among trusted peers; asymmetric signing (Ed25519) and adversarial anti-tamper are explicitly deferred post-v1 (§3.3).

#### 2.2.4 Hash-Chain Definition

* **Genesis chain hash (`turn_seq == 0`):** Lowercase 64-char hex `SHA-256` over the canonical UTF-8 domain-separated string `"open-hex:chain:v1|" + scenario_bundle_hash + "|" + match_id + "|" + match_seed (decimal) + "|" + initial_state_hash`.
* **Per-turn link (`turn_seq >= 1`):** Lowercase 64-char hex `SHA-256` over `"open-hex:turn:v1|" + prev_chain_hash + "|" + turn_seq (decimal) + "|" + idempotency_key + "|" + prev_state_hash + "|" + post_state_hash + "|" + canonical_steps_json_bytes`.
* Any byte alteration to headers, seed, `idempotency_key`, state hashes, or step ordering deterministically breaks the chain on verification.

#### 2.2.5 Transport-Agnostic `MatchSession` API

`MatchSession` owns the live `turn_engine::TurnEngine`, `match_id`, `match_seed`, `initial_state_hash`, committed `turn_records`, open current-turn `pending_steps` (reset on every committed `end_turn`), `checkpoints` (bounded `TurnStart`-only), `staff_dispatches` (sliding window), and `memory_envelopes` (`BTreeMap<(SideId, MajorPowerId, MemoryBankKind), StoredMemoryEnvelope>`).

| Entry Point | Signature / Behavior |
| :--- | :--- |
| `MatchSession::new` | `(scenario: Arc<StaticScenario>, match_id: String, match_seed: u64) -> Result<Self, MatchProtocolError>` — validates non-empty slug `match_id`, initializes `TurnEngine::from_static_scenario`, computes `initial_state_hash`, genesis `chain_hash`, and stores Turn-0 `TurnStart` checkpoint (`turn_seq == 0`). |
| `MatchSession::from_save_bytes` | `(scenario: Arc<StaticScenario>, save_bytes: &[u8]) -> Result<Self, MatchProtocolError>` — decodes and fully validates `SaveContainer` (versions, `body_sha256`, `scenario_bundle_hash`, hash chain, checkpoint integrity, memory raw-byte digests + inner schema/ownership), verifies `TurnEngine::from_world_unmodified` on the latest `TurnStart` checkpoint matches `latest_state_hash` (with zero mid-turn stage ambiguity), and restores session state. |
| `MatchSession::inspect_save_header` | `(save_bytes: &[u8]) -> Result<SaveHeader, MatchProtocolError>` — `O(1)` uncompressed header inspection without decompressing `SaveBody` (still enforces magic, format byte, length cap, exact versions, and `deny_unknown_fields`). |
| `MatchSession::to_save_bytes` | `(&self) -> Result<Vec<u8>, MatchProtocolError>` — requires `!self.engine.is_poisoned()`, `self.pending_steps.is_empty()`, and `self.engine.stage() == TurnExecutionStage::TurnStart` (enforcing the `TurnStart`-only checkpoint boundary rule), then encodes `SaveContainer` with compressed `SaveBody` and `body_sha256`. |
| `MatchSession::engine` / `engine_mut` | Access to the underlying `TurnEngine` (read-only borrow, plus controlled mutation helpers below). Callers executing turns through `MatchSession` use `begin_stage2`, `finish_stage2`, `apply_action`, and `end_turn` so `pending_steps`, `turn_records`, `checkpoints`, and `chain_hash` remain synchronized. |
| `MatchSession::begin_stage2` / `finish_stage2` / `apply_action` | Forwards to `TurnEngine`; appends the corresponding `ReplayStep` to `pending_steps` strictly on `Ok(...)` (zero recording on rejected actions or poisoned engine). |
| `MatchSession::end_turn` | `(idempotency_key: String) -> Result<(EndTurnResult, PbemTurnBundle), MatchProtocolError>` — validates non-empty non-secret `idempotency_key`, rejects poisoned engine, forwards `TurnEngine::end_turn`, appends `ReplayStep::EndTurn`, seals a `CommittedTurnRecord`, computes `chain_hash`, clears `pending_steps`, records a new `TurnStart` checkpoint (pruning to `MAX_RETAINED_CHECKPOINTS` via logarithmic retention keeping `turn_seq == 0` and latest), and returns both `EndTurnResult` and the delta `PbemTurnBundle`. |
| `MatchSession::export_turn_bundle` | `(&self, turn_seq: u32) -> Result<PbemTurnBundle, MatchProtocolError>` — returns the committed delta bundle for `turn_seq` (or `UnknownTurn` if absent). |
| `MatchSession::encode_turn_bundle_json` / `decode_turn_bundle_json` | Strict JSON serialization/deserialization (`#[serde(deny_unknown_fields)]`, exact version match, zero `memory_schema_version`, zero credential/URL fields). |
| `MatchSession::import_turn_bundle` | `(&mut self, bundle: &PbemTurnBundle) -> Result<ImportBundleOutcome, MatchProtocolError>` — validates exact versions, `scenario_bundle_hash`, `match_id`, credential hygiene, and non-empty `steps` ending in `ReplayStep::EndTurn`. **Idempotency:** if `turn_seq` is already committed with identical `idempotency_key`, `chain_hash`, `prev_state_hash`, and `post_state_hash`, returns `ImportBundleOutcome::AlreadyApplied` with zero mutation; if `turn_seq` exists with differing fields, rejects with `IdempotencyConflict`. **Next-turn validation:** requires `self.pending_steps.is_empty()`, `turn_seq == self.current_turn_seq + 1`, `prev_state_hash == self.latest_state_hash`, and `prev_chain_hash == self.latest_chain_hash`. Replays `bundle.steps` against a clean `WorldState` clone of the latest `TurnStart` checkpoint (via `turn_engine::replay_steps`), verifies `final_state_hash == bundle.header.post_state_hash` and recomputed `chain_hash == bundle.header.chain_hash`, and **only on complete match** swaps the committed engine, record, chain hash, and pruned `TurnStart` checkpoint into `self`, returning `ImportBundleOutcome::Applied`. Failed imports leave `self` byte-identical. |
| `MatchSession::record_staff_dispatch` | `(&mut self, dispatch: StaffDispatchRecord) -> Result<(), MatchProtocolError>` — validates bounds, `side_id`, and `CINV-3` credential hygiene, appends record, and evicts oldest entry when length exceeds `MAX_RETAINED_STAFF_DISPATCHES`. |
| `MatchSession::set_memory_envelope` / `memory_envelope` | Stores or reads a faction-scoped `StoredMemoryEnvelope` after verifying raw-byte `raw_sha256`, `MEMORY_SCHEMA_VERSION`, `payload_digest`, and matching `(side_id, major_power_id, bank_kind)`. |
| `MatchSession::staff_dispatches_for_side` | `(&self, side_id: &SideId) -> Vec<&StaffDispatchRecord>` — filters strictly to `side_id` (`CINV-2`) so live callers never read opposing-faction dispatches. |

*(Cross-side inspection of `staff_dispatches` or `memory_envelopes` is prohibited on live `MatchSession` outside completed matches or `ReplaySession`.)*

#### 2.2.6 Read-Only LRU-Keyframed `ReplaySession` API (`RSK-021`, `RSK-034`, `RSK-083`, `RSK-134`)

`ReplaySession` holds immutable `Arc<StaticScenario>`, `match_id`, `match_seed`, `initial_state_hash`, verified `turn_records`, seed `checkpoints` (immutable baseline `TurnStart` snapshots), a deterministic LRU cache of `WorldDynamicState` keyframes keyed by `turn_seq: u32`, `max_cache_bytes: usize` (default `DEFAULT_REPLAY_CACHE_BYTES = 16 MiB`), `current_turn_seq: u32`, and an owned `fog_of_war::ReplayObserverSession`.

* **No mutation APIs:** `ReplaySession` exposes zero `apply_action`, `end_turn`, or `&mut WorldState` methods.
* **Sole `ReplayObserverSession` Minting (`RSK-134`):** `ReplaySession` is the sole constructor of `fog_of_war::ReplayObserverSession`, unlocking pre-terminal full-map `observer_view()` and `observer_render_slice(viewport)` plus per-side `fow_view(side)` and `render_slice(side, viewport)` strictly on the read-only replay handle (never exposed on live `MatchSession` pre-victory).
* **Action-Only Deterministic Jumping (`jump_to_turn(turn_seq)`):**
  1. Validates `turn_seq <= latest_turn_seq` (else `UnknownTurn`).
  2. Selects the highest cached LRU keyframe or baseline `RetainedCheckpoint` with `key_turn_seq <= turn_seq`.
  3. Reconstructs the target `WorldState` strictly via `turn_engine::replay_steps` over `turn_records[key_turn_seq..turn_seq]`, verifying every intermediate `post_state_hash` matches its sealed record (`StateHashMismatch` on divergence). Never invokes `standard_ai`, `tactical_executor`, or `llm_orchestrator`.
  4. Inserts the reconstructed `WorldDynamicState` into the LRU cache using platform-independent deterministic byte estimation (`serialized_len_bytes` from canonical JSON encoding, independent of `usize`/allocator layout) and evicts least-recently-used non-genesis entries strictly while `cached_bytes > max_cache_bytes` (never retaining more bytes than `max_cache_bytes` once a single entry fits; if one entry alone exceeds `max_cache_bytes`, it is returned without caching so memory remains bounded).
  5. Swaps the target snapshot into the owned `fog_of_war::ReplayObserverSession` via `load_replay_snapshot`.
* **Convenience Stepping & Inspection:** `step_forward()`, `step_backward()`, `current_turn_seq()`, `total_turns()`, `state_hash()`, `cache_stats()` (`entries`, `cached_bytes`, `max_cache_bytes`, `hits`, `misses`), `observer_view()`, `observer_render_slice(viewport)`, `fow_view(side)`, `render_slice(side, viewport)`.

### 2.3 Logarithmic Checkpoint Retention Policy

When `checkpoints.len() > MAX_RETAINED_CHECKPOINTS` (`16`), retention deterministically always keeps `turn_seq == 0` (genesis) and the latest `turn_seq`, and retains earlier boundaries at exponentially doubling intervals (`1, 2, 4, 8, ...` turns back from latest) in strictly ascending `turn_seq` order, dropping the densest older interior snapshots first. This bounds save-container checkpoint count to `O(1)` (`<= 16`) while keeping jump-to-turn replay latency bounded logarithmically across 150-round campaigns.

### 2.4 Error Taxonomy

All errors are closed and strictly non-reflecting (static `&'static str` templates; never embed untrusted identifiers, payload text, or credentials).

| Type | Variants / Fields | Meaning |
| :--- | :--- | :--- |
| `MatchProtocolErrorCode` | `InvalidFormat`, `IncompatibleVersion`, `ScenarioMismatch`, `MatchMismatch`, `HashChainCorrupted`, `StateHashMismatch`, `MemoryDigestMismatch`, `CredentialRejected`, `UnknownTurn`, `IdempotencyConflict`, `InvalidBoundary`, `SessionPoisoned`, `SerializationError`, `CompressionError`, `EngineError`, `IntegerOverflow` | Closed 16-variant classification covering framing, exact-match version checks, hash/digest failures, `CINV-3` rejections, boundary/poison guards, idempotency conflicts, and engine/codec failures. |
| `MatchProtocolError` | `{ code: MatchProtocolErrorCode, message: &'static str }` | Public error type returned across all fallible `match_protocol` APIs. |

**`CINV-3` Credential/URL Rejection Rule:** A single shared recursive metadata scanner validates `match_id`, `idempotency_key`, `DispatchProvenance` fields, and `StaffDispatchRecord` headers/text, failing closed with `CredentialRejected` if any forbidden key name (`api_key`, `apikey`, `authorization`, `auth`, `token`, `secret`, `password`, `base_url`, `baseurl`, `endpoint`) or URL scheme / bearer / common API-key prefix (`http://`, `https://`, `bearer `, `sk-`, `AIza`, `x-api-key`, `x-goog-api-key`) appears (case-insensitive ASCII check).

### 2.5 System Invariants

| Invariant ID | Rule & Core Invariant Traceability |
| :--- | :--- |
| **INV-1** | **Deterministic Action-Only Replay & Cross-Target Parity (`CINV-1`):** Exporting/importing `SaveContainer` or `PbemTurnBundle` and stepping `ReplaySession` reproduces bit-identical `sim_core::WorldStateHash` and `chain_hash` values across native Rust and `wasm32-unknown-unknown` without invoking AI or tactical planners; LRU keyframe eviction uses platform-independent deterministic byte accounting. |
| **INV-2** | **Strict Faction Scoping & Replay-Only Pre-Terminal Observer (`CINV-2`):** Outbound `PbemTurnBundle`s contain strictly zero staff dispatches, agent memories, or `memory_schema_version`; `MatchSession::staff_dispatches_for_side` filters strictly to the requested side; pre-terminal `fog_of_war::ReplayObserverSession` observer projection is minted solely by read-only `ReplaySession`. |
| **INV-3** | **Zero Credentials or Endpoint URLs (`CINV-3`):** Saves, `PBEM` bundles, provenance metadata, dispatches, and error messages contain zero API keys, tokens, credentials, or `baseUrl` values; forbidden keys or prefixes reject fail-closed with `CredentialRejected`. |
| **INV-4** | **Exact Version Equality, Strict Parsing & Zero-Mutation Failure (`CINV-4`):** Every metadata/wire struct enforces `#[serde(deny_unknown_fields)]` and exact v1 equality across `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, and (on saves only) `memory_schema_version`; invalid headers, corrupted `body_sha256` or hash chains, and failed `import_turn_bundle` calls leave live session state unchanged. |
| **INV-5** | **Bounded Saves, Raw-Byte Memory Verification & TurnStart Boundary (`CINV-7`):** `SaveContainer` enforces `MAX_RETAINED_CHECKPOINTS = 16`, `MAX_RETAINED_STAFF_DISPATCHES = 256`, and `MAX_SAVE_HEADER_BYTES = 64 KiB` with zero full-log save export; `StoredMemoryEnvelope` verifies `raw_sha256` over raw UTF-8 bytes before typed `MemoryEnvelope` deserialization and slot-ownership matching; `MatchSession::to_save_bytes` and `import_turn_bundle` enforce `TurnStart`-only checkpoint boundaries. |
| **INV-6** | **Pure-Rust `wasm32` Hygiene & Frozen Upstream Preservation:** `crates/match_protocol` satisfies §2.1 dependencies (pure-Rust `flate2`/`miniz_oxide`, zero C `-sys`, zero filesystem/network I/O, panic-free lints), compiles warning-free (`-D warnings`) on native and `wasm32-unknown-unknown`, passes `cargo fmt --all -- --check` and `RUSTDOCFLAGS=-D warnings cargo doc`, and preserves `PROTOCOL_ABI_VERSION`, `xtask check`, all upstream crates, and `packages/**`. |

### 2.6 External Versions

Pinned to the workspace `rust-toolchain.toml` (`1.100.1`, Edition `2024`, including `wasm32-unknown-unknown`) and existing workspace `Cargo.toml` dependencies (`flate2 = "1.1.11"` with `default-features = false, features = ["miniz_oxide"]`, `serde`, `serde_json = "1.0.154"`, `sha2`, `thiserror`). Zero external HTTP APIs, SDKs, or models.

### 2.7 Trust Boundaries & Caller Authorization

* **Trusted-Peer v1 Scope:** `SaveContainer` and `PbemTurnBundle` payloads are treated as untrusted bytes for structural parsing, bounds checking, `CINV-3` scanning, version checking, `body_sha256`/hash-chain/raw-byte-digest verification, and replay consistency. Cryptographic sender authentication (Ed25519) is deferred post-v1 (§3.3).
* **Live Match vs. Replay Separation:** Hosts (`wasm_bridge`, CLI, `web_client`) must keep `MatchSession` and `ReplaySession` handles strictly separated; never construct `ReplaySession` to expose pre-terminal observer views during an active live game.

---

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope
* `crates/match_protocol` implementation and root `Cargo.toml` workspace registration (`members`, `default-members`).
* Native and `wasm32-unknown-unknown` verification suites per §4.3.1.

### 3.2 Explicit Non-Goals
* **File System & `IndexedDB` `StorageAdapter` I/O:** Owned strictly by TypeScript `packages/llm-orchestrator` and `packages/web-client` (`RSK-037`).
* **WebAssembly Exports & `PROTOCOL_ABI_VERSION`:** Owned strictly by `wasm_bridge` (Cut 14) and `xtask`.
* **Online Turn-Relay Server & Network Transport:** Out of scope for v1; `match_protocol` provides only the transport-agnostic `match_id`/`turn_seq`/`idempotency_key` contract.
* **New Gameplay Rules or AI Logic:** Delegated entirely to `turn_engine` and upstream crates.

### 3.3 Deferred Options

| Option | Decision | Rationale |
| :--- | :--- | :--- |
| Asymmetric signing (Ed25519) & adversarial anti-tamper on `PBEM` bundles | **Deferred post-v1** | Trusted-peer v1 assumptions (`RSK-002`) require only hash chains for accidental corruption and replay divergence detection. |
| Automated schema/checkpoint migration scripts & minor-bump default elision | **Deferred / Rejected for v1** | Exact version equality with clean incompatible-version rejection (`RSK-077`) keeps v1 protocol parsing strict and unambiguous. |
| Adversarial decompressed save-bomb caps | **Rejected for v1** | Dropped under trusted-friends v1 scope (`RSK-103`), while still bounding `SaveHeader` allocation (`64 KiB`). |
| Full-log staff-dispatch export inside `SaveContainer` | **Rejected** | Removed per `RSK-021`/`RSK-056` to keep save containers bounded; full traces belong in optional CLI `.jsonl` sidecar logs. |
| `TurnExecutionStage` persistence inside `WorldState` for mid-turn checkpoints | **Rejected for v1** | `TurnStart`-only checkpoint boundaries (`DEC-098`) eliminate mid-turn stage ambiguity without modifying frozen `sim_core` or `WorldStateHash`. |

---

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :---: | :--- | :--- |
| [ ] | `crates/match_protocol/Cargo.toml` | unit, linter |
| [ ] | `SaveContainer` codec (`SaveHeader`, `SaveBody`, `CommittedTurnRecord`, `RetainedCheckpoint`, `StaffDispatchRecord`, `DispatchProvenance`, `StoredMemoryEnvelope`) | unit, linter |
| [ ] | `PbemTurnBundle` codec (`PbemTurnBundle`, `PbemTurnBundleHeader`) | unit, linter |
| [ ] | `MatchSession` | unit, linter |
| [ ] | `ReplaySession` (LRU keyframe cache & `ReplayObserverSession` minting) | unit, linter |
| [ ] | Error taxonomy (`MatchProtocolError`, `MatchProtocolErrorCode`) | unit, linter |
| [ ] | Root `Cargo.toml` workspace registration | linter |

### 4.2 Invariant & Requirement Coverage Table

All requirements and invariants below are verified via deterministic assertions.

| Requirement / Invariant | Primary Verification Tier |
| :--- | :--- |
| **G-1** | `unit` |
| **G-2** | `unit` |
| **G-3** | `unit` |
| **G-4** | `unit` |
| **G-5** | `unit` |
| **G-6** | `unit` |
| **G-7** | `unit` |
| **INV-1** | `unit` |
| **INV-2** | `unit` |
| **INV-3** | `unit` |
| **INV-4** | `unit` |
| **INV-5** | `unit` |
| **INV-6** | `linter` |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

1. **Native unit & integration tests:** `cargo test -p match_protocol` covering:
   * `SaveContainer` round-trip encoding/decoding (`OHSV` frame, `O(1)` `inspect_save_header`, `body_sha256` corruption rejection, `MAX_SAVE_HEADER_BYTES` rejection, trailing-byte rejection, `flate2`/`miniz_oxide` compression);
   * Exact-match version matrix rejecting mismatches in `schema_version`, `protocol_version`, `ruleset_version`, `canonical_hash_version`, and (on saves) `memory_schema_version`, plus strict `#[serde(deny_unknown_fields)]` rejection on every metadata struct;
   * Logarithmic sparse checkpoint retention capping strictly at `MAX_RETAINED_CHECKPOINTS = 16` while keeping genesis (`0`) and latest `turn_seq`, and enforcing `TurnStart`-only save boundaries (`to_save_bytes` rejects mid-Stage-2, mid-turn pending actions, and poisoned engine);
   * Sliding-window `StaffDispatchRecord` retention (`MAX_RETAINED_STAFF_DISPATCHES = 256`), per-side filtering (`staff_dispatches_for_side`), and `CINV-3` recursive rejection of forbidden credential/URL keys and prefixes across `match_id`, `idempotency_key`, dispatches, and provenance;
   * `StoredMemoryEnvelope` raw-byte `raw_sha256` verification before typed `MemoryEnvelope` deserialization, inner `MEMORY_SCHEMA_VERSION`/`payload_digest` checks, duplicate slot rejection, and `(side_id, major_power_id, bank_kind)` ownership mismatch rejection;
   * `PbemTurnBundle` export/import across fresh peer sessions reproducing bit-identical `WorldStateHash` and `chain_hash` (including explicit `BeginStage2`, `FinishStage2`, `Action`, `EndTurn` steps), strict exclusion of `memory_schema_version`/dispatches/memories/checkpoints, idempotent `AlreadyApplied` re-import, `IdempotencyConflict` on divergent duplicate `turn_seq`, and zero-mutation rejection on corrupted chain/hash/scenario mismatch/wrong turn;
   * `ReplaySession` action-only `jump_to_turn`, `step_forward`, `step_backward`, deterministic LRU eviction bounded by `max_cache_bytes` (including single-entry-exceeds-ceiling behavior and hit/miss accounting), state-hash divergence detection, and pre-terminal `fog_of_war::ReplayObserverSession` observer projection unlocking;
   * Non-reflecting error template checks across all 16 `MatchProtocolErrorCode` variants.
2. **WebAssembly parity:** `cargo test --target wasm32-unknown-unknown -p match_protocol` asserting bit-identical `SaveContainer` round-trip, `PbemTurnBundle` export/import, `chain_hash`, `WorldStateHash`, and LRU eviction against pinned native digests.
3. **Static lint, formatting & docs:** `cargo fmt --all -- --check`, `cargo clippy -p match_protocol --all-targets -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p match_protocol --lib -- -D warnings`, `RUSTDOCFLAGS=-D warnings cargo doc -p match_protocol --no-deps`.
4. **Workspace & contract preservation:** Full workspace `cargo test` across `default-members`, `cargo run -p xtask -- check` (unchanged `PROTOCOL_ABI_VERSION` and generated output), and zero edits to upstream crates or `packages/**`.

#### 4.3.2 Behavioral Evaluation Harness Architecture

`Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)`
