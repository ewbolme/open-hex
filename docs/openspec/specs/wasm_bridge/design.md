---
sdd_cut_archetype: module
sdd_spec_id: SPEC-wasm_bridge
sdd_level: COMPONENT
sdd_implements: wasm_bridge
sdd_impl_status: NOT_STARTED
sdd_depends_on: scenario_schema, turn_engine, match_protocol, tactical_executor, standard_ai
---

# `wasm_bridge` — The Whole Game as One WebAssembly Module

## 1. Problem Statement & Goals

### 1.1 Overview

Open-Hex is a turn-based war game on a hex map. Its rules, its computer opponent, its saves and its replays are Rust crates. Its screens and its language-model staff are TypeScript. This cut joins the two.

It delivers two things:

* **The crate `crates/wasm_bridge`.** It compiles the rules, the match session, the order executor and the Standard AI into one `.wasm` file.
* **The package `packages/wasm-bridge`**, named `@open-hex/wasm-bridge`. It loads that file in a browser page, in a Web Worker or in Node, and gives the caller one object with typed methods.

The bridge has no screens. It is shown by a Node script and by a trial page in a real browser. The next two cuts build on it: `map_renderer` (Cut 15) draws the map from its render data, and `web_client` (Cut 16) is the game a person plays.

### 1.2 Problem Statement

1. No browser can run the game today. The Rust crates compile for `wasm32`, but nothing exports them to JavaScript. `@open-hex/llm-orchestrator` already imports `@open-hex/wasm-bridge`, a package that does not exist.
2. The message set that exists, the `EngineTransport` envelope of `tactical_executor`, covers orders and views. It has no message for render data, saves, turn bundles, replays, scenario data or the Standard AI. Its shared host also ends a turn without an idempotency key, which a recorded match refuses.
3. The architecture brief and the verified code disagree. The brief gives `initWasm(): Promise<void>` and `abi_version()`; the verified consumer in `packages/llm-orchestrator/src/browser/types.ts` needs an instance with `abiVersion()`, `handleRequest()` and `free()`. The brief lists five messages; that consumer sends thirteen. The brief permits code generation on four crates only and also asks this cut for a generated `ScenarioSummaryDto`. This design follows the verified code and supersedes the brief on these three points.
4. A client that had to combine the crates' own rules (who may see what, how a finished turn is closed, what follows an AI error) could get each of them wrong. The rules belong on one side of the boundary, once.

### 1.3 Measurable Goals

"The real pack" is `scenarios/europe_atlantic`: 192 x 108 = 20,736 hexes, 84 chunks. "The build machine" is the Linux x86_64 machine on which the cut is verified. Times are for a release build, measured in the browser inside a worker and from the call to its parsed result. A missed number needs an amendment of this design.

| ID | Goal | Measure on the real pack |
| :--- | :--- | :--- |
| G-1 | A person can play, save and watch a game with this module alone | With this one module and no game server, a browser page loads the Europe scenario, starts a match, shows one side only what it may see, takes a player's legal orders and refuses illegal ones, lets the Standard AI play the other powers, saves and loads in the middle of a turn, and watches the replay of a finished match. A Node script does the same. |
| G-2 | Starting is quick | `loadScenario` at most 1 s. `startMatch` at most 0.5 s. |
| G-3 | The map can be redrawn while playing | Render data of one side for the whole map, nothing held: at most 250 ms and 10 MB of JSON text. The same read with every chunk held and nothing changed: at most 60 ms and 200 KB. |
| G-4 | Orders feel immediate | `validate_action` and then `apply_action` of one ground move: at most 100 ms together, when the boundary save of §2.6.1 exists. |
| G-5 | The opponent does not keep the player waiting | `playStandardAiTurn` over one whole game: median at most 0.5 s, worst at most 3 s. |
| G-6 | A player can save at any time | `prepareSave`, `saveMatch` and `loadMatch` each at most 3 s, at the start of a match and at the end of a whole game. After a load the state hash equals the hash at the save, open turn included, and no draft step is dropped. |
| G-7 | A replay can be watched | Opening the replay of a whole game at most 3 s. One step forward at most 1 s. |
| G-8 | Long sessions do not fill memory | Ten cycles of load scenario, start, one AI round, save, load, close: linear memory after cycle 10 is at most 5% above its size after cycle 3, and at most 1 GiB. |
| G-9 | The same game as native | A three-round game with seed 1939 through `playStandardAiTurn` ends with the state hash `AI_THREE_ROUND_STATE_HASH` that `europe_atlantic_harness` records. |
| G-10 | The orchestrator works unchanged | `createWasmEngineTransport` of `@open-hex/llm-orchestrator` plays a power turn over this package without a change to the orchestrator's source, and recovers after a trap. |
| G-11 | The package builds offline | With the tools of §2.9 installed and the dependencies fetched, the build makes both outputs with no network access. |

Known figures behind the targets, all for `wasm32` under Node: scenario load about 220 ms; one side's view about 12 ms; AI power turn median 0.23 s, worst 1.16 s. Native figures: the body of a save is 54 MB of JSON and 0.7 MB compressed; save 0.22 s, load 0.55 s; a replay keyframe about 3.4 MiB. Not measured yet: any browser figure, save and load on `wasm32`, and the size of render data. §4.3.4 says what the build tries first.

### 1.4 References & Terminology

* **Instance:** one WebAssembly instance with its own linear memory, and the object that `initWasm` returns for it.
* **Linear memory:** the memory of a WebAssembly instance. It can grow and never shrinks.
* **Trap:** a WebAssembly fault that stops a call. JavaScript sees a `WebAssembly.RuntimeError`.
* **Envelope:** the JSON requests and responses of `EngineTransportRequest` and `EngineTransportResponse`.
* **Live match:** the one match being played in an instance, a `match_protocol::MatchSession`.
* **Replay:** a read-only view of a finished match, a `match_protocol::ReplaySession`.
* **Power turn:** the turn of one major power. A **round** is one power turn of every major power.
* **`turn_seq`:** the number of power turns closed so far in a match.
* **Closed (sealed) turn:** a power turn recorded in the match's hash chain. A turn is closed by ending it, or by a terminal seal when the match was won inside it.
* **Clean boundary:** the moment between two power turns, with nothing recorded of the next one. `match_protocol` can save only there.
* **Open turn:** the current power turn once it has at least one step or a stored staff dispatch.
* **Local side:** a side whose powers are played on this host, by a person, the Standard AI or a language-model staff.
* **Chunk:** a block of 16 x 16 hexes, the unit in which render data is cached.
* **View epoch:** a number that changes when revisions start anew (§2.4.1).
* **Open-turn draft:** the steps of the open turn, kept in a save beside the clean boundary.
* **Turn bundle:** one closed power turn as JSON, for play by e-mail (PBEM).
* **DTO:** a type whose JSON form crosses the boundary. A **root DTO** is one that `xtask` exports by name, together with the types it contains.
* **`CINV-` and `RSK-` identifiers:** the core invariants and the triage rows of `docs/openspec/architecture_brief.md`.

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TB
    subgraph host["Browser page, Web Worker or Node (same instance API)"]
        client["web_client, map_renderer, trial page or script"]
        orchestrator["llm-orchestrator: WASM transport"]
        policy["fallback-policy of this package"]
        wrapper["Wrapper: initWasm and instance"]
    end
    subgraph module["One .wasm module, one linear memory"]
        dispatch["Dispatch core"]
        loader["Scenario slot: scenario_schema"]
        live["Match slot: MatchSession"]
        replay["Replay slot: ReplaySession"]
        ai["standard_ai"]
        executor["tactical_executor"]
    end
    client --> wrapper
    orchestrator -- "handleRequest" --> wrapper
    orchestrator --> policy
    policy --> wrapper
    wrapper -- "JSON text, copied bytes" --> dispatch
    dispatch --> loader
    dispatch --> live
    dispatch --> replay
    dispatch --> ai --> live
    dispatch --> executor --> live
```

* **Dispatch core.** Ordinary Rust with no JavaScript type in it, so that native tests reach every rule. It owns the three slots.
* **Export layer.** A thin `wasm-bindgen` layer over the core. It converts text and bytes only.
* **Wrapper.** Committed TypeScript in `packages/wasm-bridge`. It loads the module, checks its version, turns JSON into typed values, and tracks whether an instance is alive.

The crate names `scenario_schema`, `sim_core`, `fog_of_war`, `turn_engine`, `match_protocol`, `tactical_executor` and `standard_ai` as dependencies, because it uses types of each directly. Its only external dependencies are `wasm-bindgen`, `js-sys`, `serde` and `serde_json`, plus `schemars` and `ts-rs` behind the feature `codegen`.

**Changes to what exists.**

| Existing thing | Change |
| :--- | :--- |
| Source of the earlier Rust crates | None by hand. `crates/tactical_executor/src/protocol_abi.rs` is a generated file and is generated again. |
| `crates/xtask` | Registers the root DTOs of §2.7.1 and enables `wasm_bridge/codegen`. |
| `PROTOCOL_ABI_VERSION` | **Changes**, because the set of exported types grows. The generated files change on every machine at once; an older client and a newer module refuse each other. |
| `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js` | The pinned digest in `EXPECTED_ABI_DIGEST` takes the new value. |
| Root `Cargo.toml`, `Cargo.lock`, `pnpm-lock.yaml`, `.gitignore` | The crate joins the members and default members, `js-sys` joins the workspace dependencies, and `packages/wasm-bridge/dist/` is ignored. |
| `@open-hex/llm-orchestrator` | None. Its optional import now resolves. |

### 2.2 Public Interface: Module and Instance

#### 2.2.1 `initWasm`

`initWasm(options?: InitWasmOptions): Promise<WasmBridgeInstance>` is the one entry point, the same on the web and in Node (RSK-094).

| Option | Type | Meaning |
| :--- | :--- | :--- |
| `forceFreshInstance` | `boolean`, default `false` | `true`: make a new WebAssembly instance with new linear memory and make it the current one. The former instance is not freed. |
| `wasmLocation` | `string` or `URL`, optional | Where the `.wasm` file is, as a URL or, in Node, a file path. Without it the wrapper takes the file beside its own build output. The location last given is used for later instances too. |

Rules:

* **One current instance.** Without `forceFreshInstance`, `initWasm` returns the current instance of this JavaScript context when it is neither dead nor freed, and otherwise makes a new one. The orchestrator's transport and the client therefore reach the same match when both call `initWasm()`. Calls that overlap share one creation. Whoever calls `free()` frees the instance for all its holders; the orchestrator's transport calls it when the transport is shut down.
* **Version check.** Before it hands out an instance, `initWasm` compares `abiVersion()` with `PROTOCOL_ABI_VERSION` of `@open-hex/protocol-types`. When they differ it rejects with `ABI_MISMATCH`, names both values, and frees what it made (RSK-126).
* A file that cannot be fetched, compiled or instantiated rejects with `MODULE_LOAD_FAILED`.

#### 2.2.2 Rules for every method

* **Synchronous.** Every method of an instance runs to its end before it returns. An instance has no threads and starts no worker; the thread that made it is the only one that can use it (RSK-004).
* **Values.** Structured values cross the WebAssembly boundary as JSON text. Every method except `handleRequest` and the turn-bundle methods takes and returns the parsed value, typed by `@open-hex/protocol-types`.
* **Bytes.** Binary values are `Uint8Array` copies, in both directions. A caller never receives a view into linear memory.
* **Numbers.** A 64-bit value crosses as a string: a match seed as 16 lower-case hexadecimal digits (`MatchSeedHex`), other unsigned 64-bit counts as decimal digits. Signed 64-bit figures of a scenario cross as `SafeI64`, a JSON number within JavaScript's safe range.
* **Field names** are in snake_case. Unknown fields are refused. An optional field may be absent or `null` in a request and is always present, as a value or `null`, in an answer.
* **Errors.** `handleRequest` answers with the envelope's `error` response. Every other method throws a `WasmBridgeError` (§2.7).
* **No partial change.** A method that fails leaves all slots as they were, unless its row or §2.3.4 says otherwise.

In the tables below each method can also fail with `INVALID_REQUEST`, `INSTANCE_DEAD`, `INSTANCE_FREED` and `INTERNAL_ERROR`; these are not repeated.

#### 2.2.3 Life of the instance

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `abiVersion()` | `string` | The `PROTOCOL_ABI_VERSION` compiled into the module. |
| `handleRequest(requestJson: string)` | `string` | One envelope request (§2.3). |
| `getMemoryStatistics()` | `MemoryStatisticsDto` | None. |
| `free()` | nothing | Gives up all slots and the linear memory. A second call, or a call on a dead instance, does nothing more and does not throw. |

#### 2.2.4 Scenario

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `loadScenario(archive: Uint8Array)` | `ScenarioSummaryDto` | Fills the scenario slot from the bytes of an `.openhex` archive. On success the live match and the replay are closed. `SCENARIO_LOAD_FAILED`. |
| `getScenarioSummary()` | `ScenarioSummaryDto` | `SCENARIO_NOT_LOADED`. |
| `getScenarioReference()` | `ScenarioReferenceDto` | `SCENARIO_NOT_LOADED`. |
| `getAssetManifest()` | `AssetManifest` or `null` | `null` for a pack without art. `SCENARIO_NOT_LOADED`. |
| `getAssetPng(atlasId: string)` | `Uint8Array` | The PNG file of one key of the manifest's `atlases`. `ASSET_NOT_FOUND`, `SCENARIO_NOT_LOADED`. |

The bytes are checked by `scenario_schema` alone; its limits on archive and image size apply. The scenario itself stays in Rust. The caller makes object URLs from PNG bytes; the bridge makes none, because Node has none.

#### 2.2.5 Live match

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `startMatch(request: StartMatchRequestDto)` | `MatchStatusDto` | Starts a match on the loaded scenario and replaces the live match. `SCENARIO_NOT_LOADED`, `MATCH_PROTOCOL_ERROR`, `ENGINE_ERROR`. |
| `getMatchStatus()` | `MatchStatusDto` | `MATCH_NOT_OPEN`. |
| `closeMatch()` | nothing | Empties the match slot. Does nothing when it is empty. |

Orders, the two strategic stage changes, views for a side, turn logs and the end of the turn go through `handleRequest`; there is no second way to do them.

**`match_id`.** `startMatch` takes an optional `match_id` and passes it to `match_protocol`, which accepts 1 to 128 characters of `A-Z a-z 0-9 . _ -` and refuses text that looks like a credential. Without one the bridge uses `match-` followed by the 16 digits of the seed. Two matches with the same seed then share an identifier, so a client that plays by e-mail must supply its own.

#### 2.2.6 Views and render data

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `getRenderData(request: RenderDataRequestDto)` | `RenderDataDto` | §2.4. `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`, `SIDE_NOT_LOCAL`, `FOW_ERROR`. |
| `getObserverView(source: "live" \| "replay")` | `ObserverView` | The whole map without fog. For `live` only after the match has ended. `FOW_ERROR` with `OBSERVER_NOT_ALLOWED` before that; `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`. |
| `getReplayFowView(sideId: string)` | `FowView` | One side's view at the replay's position. `REPLAY_NOT_OPEN`, `FOW_ERROR`. |

#### 2.2.7 Standard AI

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `playStandardAiTurn(request: StandardAiTurnRequestDto)` | `StandardAiTurnDto` | Plays and closes the active power's turn (§2.5.1). `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_ENDED`, `STANDARD_AI_ERROR`. |
| `planStrategicFallback(request: StrategicFallbackRequestDto)` | `StrategicFallbackDto` | Changes nothing in the match. `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_ENDED`, `NOT_ACTIVE_TURN`. |
| `planTheaterFallback(request: TheaterFallbackRequestDto)` | `TheaterFallbackDto` | May apply garrison actions (§2.5.2). The same errors. |

#### 2.2.8 Save and load

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `prepareSave()` | nothing | Makes the boundary save of §2.6.1 when it is missing and the match is at a clean boundary; otherwise does nothing. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`. |
| `saveMatch()` | `Uint8Array` | A save file, at any moment of a match. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`. |
| `inspectSave(save: Uint8Array)` | `SaveSummaryDto` | Reads the headers only and needs no scenario. `SAVE_FORMAT_INVALID`, `MATCH_PROTOCOL_ERROR`. |
| `loadMatch(save: Uint8Array, request: LoadMatchRequestDto)` | `LoadMatchReportDto` | Replaces the live match. `SCENARIO_NOT_LOADED`, `SAVE_FORMAT_INVALID`, `MATCH_PROTOCOL_ERROR` (among them `SCENARIO_MISMATCH` when the loaded scenario is another one). |

#### 2.2.9 Turn bundles

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `exportTurnBundle(turnSeq: number)` | `string` | The bundle of a closed turn as opaque JSON text. Until the match has ended only turns of local sides. `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_PROTOCOL_ERROR`. |
| `importTurnBundle(bundleJson: string)` | `ImportTurnBundleReportDto` | Applies the next turn of the match, or reports that this turn was already applied. Needs a clean boundary. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`. |

#### 2.2.10 Replay

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `openReplayFromMatch(request: OpenReplayRequestDto)` | `ReplayStatusDto` | Opens the replay of the live match once it has ended, at turn 0. Replaces the open replay. `MATCH_NOT_OPEN`, `REPLAY_NOT_FINISHED`, `MATCH_PROTOCOL_ERROR`. |
| `openReplayFromSave(save: Uint8Array, request: OpenReplayRequestDto)` | `ReplayStatusDto` | The same from a save file of a finished match. The live match is not touched. `SCENARIO_NOT_LOADED`, `REPLAY_NOT_FINISHED`, `SAVE_FORMAT_INVALID`, `MATCH_PROTOCOL_ERROR`. |
| `moveReplay(request: ReplayMoveDto)` | `ReplayStatusDto` | Goes to a turn, one turn forward or one back. `REPLAY_NOT_OPEN`, `MATCH_PROTOCOL_ERROR` with `REPLAY_TURN_OUT_OF_RANGE`. |
| `getReplayStatus()` | `ReplayStatusDto` | `REPLAY_NOT_OPEN`. |
| `closeReplay()` | nothing | Empties the replay slot. Does nothing when it is empty. |

The replay is a handle of its own and never the live match (RSK-134). `match_protocol` forbids opening a replay to look at an unfinished match, because a save holds both sides' secrets; the bridge therefore refuses a save whose header names no victor.

#### 2.2.11 Staff records

`match_protocol` stores the dispatches and memory banks of a language-model staff in the save. These methods are the only way to them; without them a loaded game would lose what the staff remembers.

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `recordStaffDispatch(dispatch: StaffDispatchDto)` | nothing | Adds one dispatch of a local side. `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_PROTOCOL_ERROR`. |
| `setMemoryEnvelope(sideId: string, envelope: MemoryEnvelope)` | nothing | Stores one memory bank of a local side's power. The same errors. |
| `getStaffRecords(request: StaffRecordsRequestDto)` | `StaffRecordsDto` | The dispatches and memory banks of one side. Live: a local side; any side after the match has ended. Replay: any side. `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`, `SIDE_NOT_LOCAL`. |

### 2.3 The Envelope over a Recorded Match

#### 2.3.1 Requests

The wire types are those of `tactical_executor`, unchanged, and the answers are those of its shared host for the same engine (RSK-037). The bridge serves them over `MatchSession` with an adapter of its own, because the shared host ends turns without a key. Only the points below are particular to the bridge.

| Request | Behavior in the bridge |
| :--- | :--- |
| `init_match` | Checks the version, decodes the base64 archive, and then does exactly what `loadScenario` and `startMatch` do, as one step that either succeeds or changes nothing. There is one loader (RSK-128). The limit of 23 MiB for a decoded archive stays; `loadScenario` has the larger limit of `scenario_schema`. All playable sides become local, because the request has no field for them. A source `directory_path` is answered with `UNSUPPORTED_OPERATION`. |
| `get_state_summary` | Carries `role_topology`, the tree of staff roles. |
| `get_fow_view`, `get_theater_fow_slice`, `get_turn_logs` | Without `side_id`, the active side. A side that is not local is answered with `INVALID_REQUEST`. |
| `begin_stage2`, `finish_stage2`, `get_stage2_delta_summary`, `validate_action`, `apply_action`, `execute_theater_plan` | Refused with `INVALID_REQUEST` while the active side is not local. Each change is recorded as a step of the match. |
| `end_turn` | Closes the turn with the bridge's key (§2.3.3). After the match has ended: `ENGINE_ERROR` with the fog-of-war code `MATCH_ENDED`; during the strategic stage: the same with `STAGE_VIOLATION`. |
| `shutdown` | Closes the live match and the replay and answers `shutdown_ack`. The instance stays usable. |

A request that is not JSON, or not one of the requests, is answered with `INVALID_REQUEST`. A request text over 32 MiB is answered with `FRAMING_LIMIT_EXCEEDED`.

#### 2.3.2 The bridge closes a match that is won inside a turn

When a step gives the match a victor inside a turn, the bridge closes that turn with `seal_terminal_turn` before the call returns. This holds for every method that can apply a step. The orchestrator sends no `end_turn` after such a victory, so nobody else would close it.

If the seal itself fails, the call still returns its normal answer and `MatchStatusDto.sealed` stays `false`. Every later call of `saveMatch`, `getMatchStatus`, `exportTurnBundle` or `openReplayFromMatch` tries the seal again first.

#### 2.3.3 Idempotency keys

The key of a turn is `turn-` followed by its `turn_seq` in decimal. It is unique in a match, and a turn played again after a load gets the same key. Two different versions of one turn therefore conflict at the other player's host instead of both being accepted.

#### 2.3.4 A damaged session

An engine fault can leave the session unusable ("poisoned"). Before the failing call returns, the bridge restores the last clean boundary with `recover_last_clean_turn`. The open turn is lost, the view epoch changes, and the error says so: `turn_discarded` is `true` in a `BridgeErrorDto`, and the message of an envelope error says that the open turn was discarded. When the restore fails too, the bridge closes the match and sets `match_closed`; the client then loads its last save. No later call ever meets a poisoned session.

### 2.4 Render Data

#### 2.4.1 Revision-cached chunks

The bridge sends whole chunks and leaves out those that the caller already holds (RSK-047). The caller names a viewport, a rectangle of hexes, and the chunks it holds with their revisions. The reply names every chunk in the viewport and contains only those whose revision differs.

* **Cache key.** A chunk is cached under the view epoch, the source, the viewer, the chunk's identifier and its revision. Revisions are counted per viewer, so chunks of one viewer say nothing about another's.
* **View epoch.** A whole number that starts at 1 in each instance and rises with every started or loaded match, every restore of §2.3.4 and every opened replay. It is needed because those operations start revisions again at 1, and an old chunk would then look current. When the epoch in the request is not the one of the source, the bridge ignores the held chunks and sends all. An epoch means nothing in another instance: a client must drop its cache with the instance.
* **Revisions** come from `fog_of_war`, which raises a chunk's revision when anything drawn in it changes for that viewer (RSK-046).
* **Strategic stage.** Between `begin_stage2` and `finish_stage2` the map of the active side is frozen, and a read for the other side fails with `STAGE_VIOLATION`.

#### 2.4.2 Types

`RenderDataRequestDto`

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `source` | `live` or `replay` | Which slot to read. |
| `viewer` | `{ "kind": "side", "side_id" }` or `{ "kind": "observer" }` | A live match allows a local side, and the observer only after its end. A replay allows any viewer. |
| `viewport` | `HexRect`, optional | Inclusive bounds `min_x`, `min_y`, `max_x`, `max_y`, cut to the map. Absent: the whole map. |
| `held_epoch` | `u32`, optional | The view epoch of the held chunks. |
| `held_chunks` | list of `{ chunk_id: u32, chunk_revision: u32 }` | The chunks the caller holds for this source and viewer. At most one entry per chunk, otherwise `INVALID_REQUEST`. |

`RenderDataDto`

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `view_epoch` | `u32` | §2.4.1. |
| `chunk_ids` | list of `u32` | Every chunk of the viewport, ascending. |
| `chunks` | list of `RenderSliceChunk` | The chunks of the viewport that the caller lacks, ascending by `chunk_id`. |
| `viewing_side`, `is_observer`, `turn`, `active_side`, `active_power`, `victor`, `state_revision`, `viewport`, `weather_zones`, `convoy_routes`, `command_links` | as in `RenderSlice` | Always complete. |

`RenderDataDto` is a type of its own, because `fog_of_war` lets no other crate build a `RenderSlice`. Its parts are the generated types that exist.

The chunks built and sent follow the viewport, not the map. The first read after a change also pays for the refresh of that viewer's visibility in `fog_of_war`, which covers the whole map once; further reads before the next change do not. A client that pans or redraws without a change must use its cache and not call the bridge in every frame.

### 2.5 Standard AI

#### 2.5.1 A whole power turn

`playStandardAiTurn` is for a computer opponent. It plays the active power with `play_power_turn` and closes the turn, so a client cannot leave it half done:

1. The match seed is the session's. The prior standing orders are those of the request; an object that cannot be read as a standing-order summary counts as none.
2. Success without a victor: the bridge ends the turn with its key.
3. Success with a victor: the bridge seals the turn (§2.3.2) and does not end it.
4. An error of the AI other than "the match has ended": the steps already applied stay. The bridge leaves the strategic stage when the turn is still in it, ends the turn once (or seals it when those steps won the match), and the result carries `ai_error`. The AI is not called again in that turn.
5. If the turn cannot be closed after such an error, the bridge throws `STANDARD_AI_ERROR`. Before it does, it restores the clean boundary as in §2.3.4 when the session is poisoned (`turn_discarded`), and otherwise closes the match (`match_closed`).

**After the call the match is never left with an open turn.** Whether the call returns or throws, the match is at a clean boundary, has ended, or is closed.

The AI is deterministic and fails again at the same boundary. After `turn_discarded`, or after loading its last save when the match was closed, a client must not repeat the call for that turn; it passes the turn without orders by `end_turn`.

The turn may already be open: the AI plays from any stage.

`StandardAiTurnRequestDto` has the one optional field `prior_standing_orders` (`StandingOrderSummaryDto`). A caller that plays all powers with the Standard AI leaves it out. To keep orders of a language-model High Command in force for their three rounds, the caller passes that summary again in each turn.

`StandardAiTurnDto`

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `side_id`, `major_power_id`, `turn` | as in the envelope | Whose turn, which round. |
| `turn_seq` | `u32` | Number of the turn that was closed. |
| `actions_applied` | `u32` | Actions that took effect, stage changes not counted. |
| `dropped_candidates`, `degraded_objectives`, `theaters_executed`, `units_without_orders` | `u32`, `null` after an AI error | Counts of `PowerTurnReport`. |
| `land_contact` | `bool`, `null` after an AI error | The power was at war and had an enemy hex in reach. |
| `standing_orders` | `StandingOrderSummaryDto` or `null` | What the AI ordered its theaters to do. |
| `end_turn` | `EndTurnWireResult` or `null` | The result of ending the turn, with the event log and combat reports of the side that played. `null` when the match was won inside the turn. |
| `ai_error` | `{ code, message }` or `null` | Point 4. |
| `status` | `MatchStatusDto` | The match afterward. |

Everything in this report belongs to the side that played (§2.8).

#### 2.5.2 Planners for the orchestrator's fallback

When a language model fails, `@open-hex/llm-orchestrator` asks a `FallbackPolicy` for orders. It owns the stages, the executor calls and the end of the turn, so it needs plans and not a whole turn. Two methods use the three planners of `standard_ai`.

| | `planStrategicFallback` | `planTheaterFallback` |
| :--- | :--- | :--- |
| Request fields | `side_id`, `major_power_id`, `turn`, `prior_standing_orders?` | the same and `theater_command_id` |
| During the strategic stage | Plans strategic actions on the current Stage 2 validation view, which shows what earlier stages of this turn spent. Then plans directives on the same view. | Refused with `FOW_ERROR` and the code `STAGE_VIOLATION`. |
| Outside it | Returns no actions and only plans directives, on the active side's current view. The orchestrator calls it this way when it has no directives in its last stage. | Plans the theater. |
| Result fields | `actions: TurnAction[]`, `standing_orders` or `null`, `planner_error` or `null` | `plan: TheaterPlanBundle` or `null`, `garrison_actions_applied: u32`, `garrison_actions_refused: u32`, `planner_error` or `null`, `match_ended: bool` |

Rules:

* A request whose side, power or turn is not the active one fails with `NOT_ACTIVE_TURN`.
* **One directive plan per power turn.** The first theater call of a power turn outside the strategic stage makes the directive plan. The bridge keeps it, with the view it was made on, and uses both for every theater of that turn. They are dropped when the turn is closed, restored or loaded.
* Each directive goes to the theater planner exactly as the directive planner returned it.
* **Garrison actions.** Before it returns, `planTheaterFallback` validates and applies the theater's garrison actions, because the orchestrator's result type has no field for them. Refused ones are counted and dropped. Applied ones are steps of the match. They are missing from the orchestrator's own list of committed actions, so a client must restore a match from a save of the bridge and never from that list.
* **A planner error is a result, not a failure.** It fills `planner_error`. A failed strategic planner gives no actions; a failed directive planner gives `standing_orders: null` and, for a theater, `plan: null`; a failed theater planner gives `plan: null`.

#### 2.5.3 The ready policy

`@open-hex/wasm-bridge/fallback-policy` exports `createStandardAiFallbackPolicy(options: StandardAiFallbackPolicyOptions): FallbackPolicy`.

| Option | Type | Meaning |
| :--- | :--- | :--- |
| `currentPlanner` | function returning a `StandardAiPlanner` or a promise of one | Asked on every call, so that the policy follows a fresh instance after a trap. In the instance's own thread, a call of `initWasm` serves. |
| `trivialPolicy` | `FallbackPolicy` | The orchestrator's `createDefaultFallbackPolicy("hold")`, passed in by the caller. |

`StandardAiPlanner` is the pair of planner methods, whose results may also be promises. An instance is one; so is a client's proxy to an instance in a worker.

| Seam call | What the policy returns |
| :--- | :--- |
| `policyId`, `theaterFallbackMode` | `standard_ai`, `hold`. |
| `resolveStrategicFallback` | The bridge's actions, and its standing orders as `standingDirectives`. With `standing_orders: null`: the trivial policy's directives and the bridge's actions. |
| `resolveTheaterFallbackPlan` | `generated_plan` with the plan. With `plan: null`: `policy_mode` with `hold` and no prior plan, so the executor holds that theater. |
| Either, when the planner throws | The trivial policy's result. The policy never throws and never turns a planner failure into a failed turn. |

The policy sends the directives the orchestrator passes as `prior_standing_orders`. It ignores the seed the orchestrator passes; the bridge uses the session's.

The package names `@open-hex/llm-orchestrator` as an optional peer dependency and imports only types from it (RSK-090). The dependency in the other direction is optional too, so neither package needs the other at run time, and in the workspace the orchestrator builds first.

### 2.6 Saves

#### 2.6.1 The boundary save

`match_protocol` can write its save container only at a clean boundary, and no function gives back an older one. So that a player can save in the middle of a turn, the bridge keeps the container of the last boundary, the **boundary save**, about 0.7 MB.

| Event | Boundary save |
| :--- | :--- |
| `prepareSave`, or `saveMatch` at a clean boundary | Made when missing. |
| The first step of a turn through the envelope or `planTheaterFallback`, or the first dispatch stored for a turn that is not closed | Made first when missing. This call then takes as long as a save. |
| `playStandardAiTurn` at a clean boundary | Not made; the call is never interrupted between steps. |
| A turn is closed or imported, or a memory bank or a dispatch of a closed turn is stored at a clean boundary | Dropped. |
| `loadMatch` | The container just loaded is kept. |

A client should call `prepareSave` when a person's turn begins, so that the first order does not wait. When the boundary save cannot be made, the step that needed it is refused and nothing changes. An open turn therefore always has its boundary save, and `saveMatch` never lacks one.

#### 2.6.2 Save file

`saveMatch` at a clean boundary or after the end returns the container as it is. With an open turn it returns:

| Bytes | Content |
| :--- | :--- |
| 4 | The ASCII text `OHWB` |
| 2 | Format version, unsigned, little-endian: 1 |
| 4 | Length of the draft in bytes, unsigned, little-endian, at most 16 MiB |
| as given | The draft, JSON in UTF-8 |
| the rest | The container of the clean boundary |

The draft has the fields `match_id`, `turn_seq` (that of the boundary), `steps` (the session's pending steps), `staff_dispatches` and `memory_envelopes` (what was stored since the turn opened). To a client the whole file is opaque (RSK-125). `loadMatch` and `openReplayFromSave` accept both forms, so a container from another host of `match_protocol` loads too.

#### 2.6.3 Loading

1. The container is decoded and verified by `match_protocol`.
2. The draft must belong to it: equal `match_id` and `turn_seq`. Otherwise `SAVE_FORMAT_INVALID`.
3. Each step is validated and applied in order; one that no longer applies is counted and skipped. Then the dispatches and memory banks are stored in the same way.
4. Only then does the new match replace the old one. An error in steps 1 and 2 leaves the old match open.

`LoadMatchRequestDto` has `local_sides` (required; a save does not name them) and `discard_draft` (`bool`, default `false`). With `discard_draft` the draft is not read and the match starts at the clean boundary, which also rescues a save whose draft is damaged.

`LoadMatchReportDto`: `draft_steps_applied`, `draft_steps_dropped`, `draft_records_dropped` (dispatches and memory banks), all `u32`; `state_hash: DigestHex`; `status: MatchStatusDto`.

After a load the event logs and combat reports of earlier turns are gone; `match_protocol` does not save them. Those of the open turn return with the draft.

### 2.7 Data Types and Errors

#### 2.7.1 Root DTOs of this cut

Each is exported by `xtask` as a TypeScript type and a JSON schema: `ScenarioSummaryDto`, `ScenarioReferenceDto`, `StartMatchRequestDto`, `MatchStatusDto`, `RenderDataRequestDto`, `RenderDataDto`, `StandardAiTurnRequestDto`, `StandardAiTurnDto`, `StrategicFallbackRequestDto`, `StrategicFallbackDto`, `TheaterFallbackRequestDto`, `TheaterFallbackDto`, `LoadMatchRequestDto`, `LoadMatchReportDto`, `SaveSummaryDto`, `ImportTurnBundleReportDto`, `OpenReplayRequestDto`, `ReplayMoveDto`, `ReplayStatusDto`, `StaffDispatchDto`, `StaffRecordsRequestDto`, `StaffRecordsDto`, `MemoryStatisticsDto`, `BridgeErrorDto`.

The code generators are behind the feature `codegen`, which only `xtask` enables. `wasm_bridge` is the fifth crate with that feature; this widens the rule of RSK-079, whose purpose stands: no generator is in the `.wasm`. Types of `match_protocol`, `standard_ai` and `scenario_schema` that have no generated form are mirrored by DTOs of this crate. A new field on one of those types needs an amendment here.

**`ScenarioSummaryDto`**, for a setup screen:

| Field | Type |
| :--- | :--- |
| `scenario_id`, `display_name`, `bundle_hash`, `schema_version`, `ruleset_version` | `string` |
| `license`, `attribution` | `string` or `null` |
| `map_width`, `map_height` | `u16` |
| `calendar` | `{ start_year: i32, start_month: u8, start_day: u8, days_per_round: u16, max_rounds: u32 }` |
| `sides` | list of `{ side_id, playable_side: PlayableSide or null }`; `null` is a neutral side |
| `major_powers` | list of `{ major_power_id, side_id, playable: bool, initial_belligerent: bool }` |
| `has_assets` | `bool` |
| `warnings` | list of `{ kind: "unknown_sprite_key", section: string, index: u32 }` |

**`ScenarioReferenceDto`**, the public data a screen needs to explain what it shows. It is constant for a scenario.

| Field | Entries |
| :--- | :--- |
| `nations` | `{ nation: NationId, side_id, controlling_major_power_id or null, capital_hex: HexCoord, spawnable_midgame: bool }`, in identifier order; these are values at the start |
| `ground_unit_types` | `{ unit_type_id }` and every field of `GroundUnitTypeDef` |
| `naval_unit_types` | `{ unit_type_id }` and every field of `NavalShipTypeDef` |
| `air_unit_types` | `{ unit_type_id }` and every field of `AirWingTypeDef` |
| `tech_tracks` | `{ tech_track_id, max_tier, tier_costs_ic, tier_modifiers }` as in `TechTrackDef` |
| `cities` | `{ hex: HexCoord, name }` |
| `sea_zones` | `{ sea_zone_id, name, adjacent_sea_zone_ids }` |
| `weather_zones` | `{ weather_zone_id, name }` |
| `decisions` | `{ event_id, major_power_id, prompt_key, default_option_id, options: [{ decision_option_id, label_key }] }` for each event that asks a power to decide |

`prompt_key` and `label_key` hold the English text itself and pass unchanged. A pack holds no display name for a nation, a unit type or a tech track; the client makes a label from the identifier. Conditions and effects of events are not exported.

**Match, save and replay:**

| DTO | Fields |
| :--- | :--- |
| `StartMatchRequestDto` | `match_seed: MatchSeedHex`, `local_sides: SideId[]` (at least one, each playable, none twice), `match_id?: string` |
| `MatchStatusDto` | `match_id`, `match_seed: MatchSeedHex`, `local_sides`, `turn_seq: u32`, `open_turn_steps: u32`, `sealed: bool` (the match has ended and its last turn is closed), `victor: PlayableSide` or `null`, `victory_points: { allies: SafeI64, axis: SafeI64 }` or `null` during the strategic stage, when the engine gives none, `view_epoch: u32`, `boundary_save_ready: bool` |
| `SaveSummaryDto` | `has_draft: bool`, and of the container's header `protocol_version`, `ruleset_version`, `scenario_bundle_hash`, `match_id`, `match_seed`, `turn_seq`, `victor` |
| `ImportTurnBundleReportDto` | `outcome: "applied" \| "already_applied"`, `status: MatchStatusDto` |
| `OpenReplayRequestDto` | `cache_budget_bytes?: u32`, default 67,108,864 (64 MiB) |
| `ReplayMoveDto` | `{ "kind": "to_turn", "turn_seq": u32 }`, `{ "kind": "step_forward" }` or `{ "kind": "step_backward" }` |
| `ReplayStatusDto` | `match_id`, `turn_seq`, `latest_turn_seq`, `turn`, `active_side`, `active_power`, `victor` or `null`, `state_hash`, `view_epoch` |
| `MemoryStatisticsDto` | `linear_memory_pages: u32` (65,536 bytes each), `boundary_save_bytes: u32`, `replay_cache` or `null` with `entries: u32` and, as decimal strings, `cached_bytes`, `max_cache_bytes`, `hits`, `misses` |

Victory points are public in a live match too: the owner of every hex is public in each side's view.

**Staff records:** `StaffDispatchDto` has the fields of `match_protocol::StaffDispatchRecord`: `sequence`, `turn_seq`, `campaign_turn`, `side_id`, `major_power_id`, `role_id`, `stage_id`, `summary_text` and `provenance` (`provider_id`, `model_id`, `prompt_static_hash`, `schema_hash`, `input_tokens`, `output_tokens`, `cached_input_tokens`, `attempts`, `fallback_used`, `fallback_cause`). `StaffRecordsRequestDto` is `source: "live" | "replay"` and `side_id`. `StaffRecordsDto` is `dispatches: StaffDispatchDto[]` and `memory_envelopes: MemoryEnvelope[]`.

**`StandingOrderSummaryDto`** is contained in the AI types and has the fields of `standard_ai::StandingOrderSummary`, which are those of the orchestrator's `StandingDirectivesSnapshot`.

#### 2.7.2 Errors

`WasmBridgeError` is a JavaScript `Error` with the readonly field `details: BridgeErrorDto`. `BridgeErrorDto` is:

| Field | Type | Filled when |
| :--- | :--- | :--- |
| `code` | bridge error code below | always |
| `message` | `string`, fixed text chosen by the program | always |
| `scenario_error` | `{ code, file, line, column, field_path }` or `null` | `SCENARIO_LOAD_FAILED` |
| `fow_error_code` | `FowErrorCode` or `null` | `FOW_ERROR`, `ENGINE_ERROR` |
| `match_protocol_error_code` | the 17 codes of `MatchProtocolErrorCode`, or `null` | `MATCH_PROTOCOL_ERROR` |
| `standard_ai_error_code` | the codes of `StandardAiErrorCode`, or `null` | `STANDARD_AI_ERROR` |
| `turn_discarded`, `match_closed` | `bool` | §2.3.4 |

This is the only list of bridge error codes:

| Code | Meaning |
| :--- | :--- |
| `MODULE_LOAD_FAILED` | The `.wasm` file could not be fetched, compiled or instantiated. |
| `ABI_MISMATCH` | Module and TypeScript types come from different builds. |
| `INSTANCE_DEAD` | An earlier call trapped. Make a fresh instance. |
| `INSTANCE_FREED` | `free()` was called. |
| `INVALID_REQUEST` | The input is malformed, has an unknown field, or breaks a rule of its type. |
| `SCENARIO_NOT_LOADED`, `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN` | The slot that the method needs is empty. |
| `SCENARIO_LOAD_FAILED` | `scenario_schema` or the scenario builder refused the archive. |
| `ASSET_NOT_FOUND` | The manifest has no such atlas. |
| `SIDE_NOT_LOCAL` | The side named, or the active side, is not played on this host. |
| `NOT_ACTIVE_TURN` | The side, power or turn of a planner request is not the active one. |
| `MATCH_ENDED` | The match has a victor and takes no more orders. |
| `REPLAY_NOT_FINISHED` | A replay was asked of a match that has not ended. |
| `SAVE_FORMAT_INVALID` | The file is neither save form, or its draft is damaged or belongs to another boundary. |
| `FOW_ERROR` | A view was refused; `fow_error_code` passes unchanged. |
| `MATCH_PROTOCOL_ERROR` | `match_protocol` refused; its code passes unchanged. |
| `STANDARD_AI_ERROR` | The AI failed and its turn could not be closed. |
| `ENGINE_ERROR` | The engine failed outside the cases above. |
| `INTERNAL_ERROR` | A result could not be written as JSON. |

Inside the envelope the upstream errors pass unchanged as an `EngineTransportError`, with its `validation_error` and `fow_error_code`. An `EngineTransportError` has no field for a match-protocol code; a refusal of `match_protocol` there is `ENGINE_ERROR`.

No message repeats text from the input. A file name or field path in `scenario_error` is what `scenario_schema` already permits.

**Traps.** When a call ends in a `WebAssembly.RuntimeError`, or in a `RangeError` raised inside the module, the wrapper marks the instance dead and throws that same error on. Every later call except `free()` throws an `InstanceDeadError`. It carries `details` with `INSTANCE_DEAD` and is itself a `WebAssembly.RuntimeError`, because the orchestrator starts its recovery only on that class: a trap in any other method is then also noticed at its next request.

### 2.8 Who May See What

* A match has a list of local sides. Every read that names a side, and every change for the active side, is refused when that side is not local. In a match by e-mail the opponent's side is not local, and its view cannot be asked for.
* Nothing both-sided leaves the bridge before the match has ended: no observer view, no observer render data, no replay, no records of a side that is not local. The observer rule is enforced upstream as well (RSK-082).
* **What the bridge cannot do.** In a single-player game the person's side and the AI's side are both local to one page. The bridge answers a read for either, and a report of the AI's turn holds what the AI's side sees and intends. Keeping both from the person is the client's duty. The bridge gives it the means: every read names one side, and no answer mixes two.
* **Saves.** A save holds the whole world and both sides' records, in the clear. It must stay with the host that made it until the match has ended; a client must offer turn bundles, and never saves, for play by e-mail. The bridge refuses to open a replay of an unfinished save, but a person with the file and other tools can read it.
* The bridge takes no API key, token or provider address, and has no field for one.

### 2.9 State, Build and Packaging

#### 2.9.1 State of an instance

| State | Entered by | What works |
| :--- | :--- | :--- |
| No scenario | `initWasm` | `loadScenario`, `inspectSave`, `init_match`, statistics |
| Scenario loaded | `loadScenario`, `closeMatch`, `shutdown` | also scenario data, `startMatch`, `loadMatch`, `openReplayFromSave` |
| Match open | `startMatch`, `loadMatch`, `init_match` | also everything of §2.2.5 to §2.2.9 and the envelope |
| Match ended | a victor, or `loadMatch` of a finished match | reads, the observer, `saveMatch`, `exportTurnBundle` of any turn, `openReplayFromMatch`; no orders |
| Dead | a trap | `free()` |
| Freed | `free()` | nothing; `free()` again is harmless |

The replay slot is independent: it is empty or open in each state from "Scenario loaded" to "Match ended". There is one live match and one replay per instance. A new one is built completely before it replaces the old one, whose memory is then used again (RSK-135). `loadScenario` empties both slots, because both belong to the scenario.

#### 2.9.2 Where an instance runs

An instance may live on the main thread, in a Web Worker or in Node. An AI turn, a save, a load and the opening of a replay are long calls that freeze the thread they run on, so a client must run the instance in a worker. The worker and its messages belong to `web_client`.

#### 2.9.3 Build

Prerequisites: the Rust toolchain of `rust-toolchain.toml`, `wasm-pack` 0.15.2, `wasm-bindgen-cli` in the version of `Cargo.lock`, Node 22 and pnpm.

`pnpm --filter @open-hex/wasm-bridge run build` is the one build command. It runs `wasm-pack` twice and then the TypeScript compiler:

| Output under `packages/wasm-bridge/` | Made by | Committed |
| :--- | :--- | :-: |
| `package.json`, `tsconfig.json`, `src/`, `scripts/`, `tests/` | people | yes |
| `dist/web/` with `wasm_bridge_bg.wasm` | `wasm-pack`, target `web` | no |
| `dist/nodejs/` with `wasm_bridge_bg.wasm` | `wasm-pack`, target `nodejs` | no |
| `dist/*.js`, `dist/*.d.ts` | the TypeScript compiler, from the wrappers in `src/` | no |

| Export of the package | Condition | Entry |
| :--- | :--- | :--- |
| `.` | `types` | one declaration file for both |
| `.` | `node` | the Node wrapper |
| `.` | `default` | the web wrapper, for pages and workers |
| `./fallback-policy` | `types`, `default` | the policy of §2.5.3 |

* The two outputs are separate directories, and the wrapper entries are the only public way in (RSK-039).
* The web wrapper, its types and the policy import nothing from `node:`.
* `wasm-opt` is off, and the build fails when the installed `wasm-bindgen-cli` differs from `Cargo.lock`, so that nothing is downloaded (RSK-078).
* The build names the crate and never uses `--workspace`; `xtask` stays outside the default members (RSK-124). `cargo tree` for the `wasm32` build lists no code-generation crate.
* **For `web_client`:** it copies `dist/web/wasm_bridge_bg.wasm` into its own output and passes the address as `wasmLocation`, or keeps the file beside the glue code. The copy is that cut's work.

### 2.10 System Invariants

| ID | Invariant |
| :--- | :--- |
| INV-1 | **Same result everywhere (CINV-1).** The same scenario, seed and steps give the same state hash through the bridge on `wasm32` as in native Rust. Imports and replays apply recorded steps and never call the AI or the executor. |
| INV-2 | **No leak between sides (CINV-2).** Before the match has ended, no answer holds anything that a side which is not local sees, owns or plans, and no both-sided data at all. An answer for one side holds nothing that is hidden from that side. |
| INV-3 | **An illegal order changes nothing (CINV-4).** Every action, from a person, a planner or a draft, is validated before it is applied. A refused one leaves the state hash and the pending steps as they were. |
| INV-4 | **Packs are data (CINV-5).** Scenario bytes enter only through the loader of `scenario_schema`, by either method. No content of a pack is executed or changed, and images leave as the PNG bytes that were validated. |
| INV-5 | **Render data follows the viewport (CINV-8).** A render read builds and sends only chunks that meet the viewport. Without a change since the viewer's last read, it does no work over the whole map. |
| INV-6 | **No panic.** The crate denies `clippy::panic`, `clippy::unwrap_used`, `clippy::expect_used` and `clippy::indexing_slicing`. Any input to any method gives a typed result or a typed error (RSK-123). No message repeats input text. |
| INV-7 | **Copies only.** No value that a method returns changes when linear memory changes or is freed. |
| INV-8 | **Single slots.** An instance holds at most one scenario, one live match and one replay. |
| INV-9 | **One version.** No instance reaches a caller unless its `abiVersion()` equals the constant of `@open-hex/protocol-types`. |
| INV-10 | **Every turn is recorded.** Each step of a live match is in its session's log, and every closed turn has a key. No method reaches an engine past the session. |
| INV-11 | **No credential.** No method, option or DTO takes an API key, token or provider address, and no save, bundle or error holds one. |

### 2.11 External Versions

Checked on 2027-01-01.

| Tool or crate | Used | Latest | Source |
| :--- | :--- | :--- | :--- |
| `wasm-bindgen`, `wasm-bindgen-cli` | 0.2.130, pinned in `Cargo.lock` | 0.2.132 (2026-12-31) | https://crates.io/api/v1/crates/wasm-bindgen , https://crates.io/api/v1/crates/wasm-bindgen-cli , https://raw.githubusercontent.com/wasm-bindgen/wasm-bindgen/main/CHANGELOG.md |
| `wasm-pack` | 0.15.2 | 0.15.2 (2026-12-16) | https://crates.io/api/v1/crates/wasm-pack , https://wasm-bindgen.github.io/wasm-pack/ |
| `js-sys` | the version that goes with `wasm-bindgen` 0.2.130 | not checked | `Cargo.lock` |
| `wasm-bindgen-test` | 0.3.80 | not checked | `Cargo.toml` |
| `serde`, `serde_json` | 1.0.229, 1.0.154 | not checked | `Cargo.toml` |
| `schemars`, `ts-rs` (only `codegen`) | 1.2.3, 12.0.1 | not checked | `Cargo.toml` |
| Rust, Node, TypeScript, pnpm | 1.100.1, 22 LTS, 6.0.3, 12.25.1 | not checked | `rust-toolchain.toml`, `package.json` |
| Browser of the trial | Chrome 156 in the desktop app's browser pane | | seen in the pane |

Assumptions about `wasm-pack` that no document confirmed; each is an early trial of the build:

* `UNVERIFIED_LIVE_ASSUMPTION`: `wasm-pack` uses an installed `wasm-bindgen-cli` of the right version and downloads none.
* `UNVERIFIED_LIVE_ASSUMPTION`: the key `wasm-opt = false` under `[package.metadata.wasm-pack.profile.release]` turns the optimizer off.

If either is false, the build script calls `cargo build` and the installed `wasm-bindgen` itself. The outputs and exports of §2.9.3 stay the same.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/wasm_bridge` and `packages/wasm-bridge` as in Section 2.
* The registration of this cut's root DTOs in `crates/xtask`, the files it generates, and the pinned digest of §2.1.
* A Node script that plays the story of G-1 on the real pack.
* `docs/openspec/specs/wasm_bridge/handoff_notes.md` with the measured figures and the duties of the client: run the instance in a worker; keep the AI side's view and report from the person; keep saves private; call `prepareSave` at the start of a person's turn; drop the render cache with the instance; restore from bridge saves only. It also tells Machine 1 about the point below.

**A known difference that stays.** The stdio host of `tactical_executor` still runs the older land-only engine, while the bridge runs `turn_engine` with land, sea, air, economy and events. The two speak the same envelope about games of different scope. This cut does not change that host.

### 3.2 Explicit Non-Goals

* **Screens, drawing and hit tests.** They belong to `map_renderer` and `web_client`.
* **A worker, its messages and its restart.** They belong to `web_client`.
* **Storing anything.** The bridge returns bytes and text; where they go is the client's choice.
* **Provider settings and calls to language models.** They belong to `llm_orchestrator`.
* **Sender authentication for saves and bundles.** `match_protocol` trusts its peer in this release.
* **A better opponent.** That is `ai_play_quality`.

### 3.3 Deferred Options

| Option | Reason |
| :--- | :--- |
| `FowDelta`, a stream of changes instead of chunks | A lost or reordered change would corrupt the client's map, and a resync path would be needed as well. Revisions exist already, and a chunk refresh corrects itself. Revisit if G-3 is missed. |
| `serde-wasm-bindgen` | The guide gives JSON between twice and a fifth of its speed, depending on the data, so it is not clearly faster. JSON text also passes to a worker and to the orchestrator unchanged. Last release 2024-02-27. Sources: https://wasm-bindgen.github.io/wasm-bindgen/reference/arbitrary-data-with-serde.html , https://crates.io/api/v1/crates/serde-wasm-bindgen |
| A binary format for render data | It would need a hand-written decoder in TypeScript beside the generated types. Revisit if G-3 is missed. |
| A worker inside the package | The package would have to choose a message form and a life cycle for every client. |
| WebAssembly threads | They need special HTTP headers and shared memory. One power turn is already within G-5. |
| `wasm-opt` | It is downloaded during the build. The file is served from the same machine; a comparable test build of the AI with the pack inside was 7.5 MB, 1.7 MB with gzip. |
| `wasm-bindgen` 0.2.132 | 0.2.131 changes how optional values are typed, and no fix after 0.2.130 is needed here. |
| Moving the stdio host to `turn_engine` | It would change a finished crate of Machine 1. |
| A function in `match_protocol` that returns the last boundary's container | It would make the boundary save of §2.6.1 unnecessary, but it changes a finished crate. It is the first remedy if G-6 or the first order of a turn is too slow. |
| Replay of an unfinished match for local sides only | `match_protocol` forbids it during a live match, and the bridge cannot tell whether a save's match is still being played elsewhere. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
|---|---|---|
| [ ] | `crates/wasm_bridge` | unit, probe |
| [ ] | `crates/wasm_bridge/Cargo.toml` and root `Cargo.toml` lines | linter |
| [ ] | `initWasm`, web wrapper | probe |
| [ ] | `initWasm`, Node wrapper | unit |
| [ ] | `@open-hex/wasm-bridge/fallback-policy` | unit |
| [ ] | `packages/wasm-bridge/package.json` | unit |
| [ ] | `packages/wasm-bridge` build script | unit, probe |
| [ ] | Node script for the story of G-1 | probe |
| [ ] | `ScenarioSummaryDto` | unit, linter |
| [ ] | `ScenarioReferenceDto` | unit, linter |
| [ ] | `StartMatchRequestDto` | unit, linter |
| [ ] | `MatchStatusDto` | unit, linter |
| [ ] | `RenderDataRequestDto` | unit, linter |
| [ ] | `RenderDataDto` | unit, linter |
| [ ] | `StandardAiTurnRequestDto` | unit, linter |
| [ ] | `StandardAiTurnDto` | unit, linter |
| [ ] | `StrategicFallbackRequestDto` | unit, linter |
| [ ] | `StrategicFallbackDto` | unit, linter |
| [ ] | `TheaterFallbackRequestDto` | unit, linter |
| [ ] | `TheaterFallbackDto` | unit, linter |
| [ ] | `LoadMatchRequestDto` | unit, linter |
| [ ] | `LoadMatchReportDto` | unit, linter |
| [ ] | `SaveSummaryDto` | unit, linter |
| [ ] | `ImportTurnBundleReportDto` | unit, linter |
| [ ] | `OpenReplayRequestDto` | unit, linter |
| [ ] | `ReplayMoveDto` | unit, linter |
| [ ] | `ReplayStatusDto` | unit, linter |
| [ ] | `StaffDispatchDto` | unit, linter |
| [ ] | `StaffRecordsRequestDto` | unit, linter |
| [ ] | `StaffRecordsDto` | unit, linter |
| [ ] | `MemoryStatisticsDto` | unit, linter |
| [ ] | `BridgeErrorDto` | unit, linter |
| [ ] | `docs/openspec/specs/wasm_bridge/handoff_notes.md` | linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| G-1 | probe | Manual / Live Check |
| G-2 | probe | Manual / Live Check |
| G-3 | probe | Manual / Live Check |
| G-4 | probe | Manual / Live Check |
| G-5 | probe | Manual / Live Check |
| G-6 | probe | Manual / Live Check |
| G-7 | probe | Manual / Live Check |
| G-8 | probe | Manual / Live Check |
| G-9 | unit | Deterministic Assertion |
| G-10 | unit | Deterministic Assertion |
| G-11 | probe | Manual / Live Check |
| INV-1 | unit | Deterministic Assertion |
| INV-2 | unit | Deterministic Assertion |
| INV-3 | unit | Deterministic Assertion |
| INV-4 | unit | Deterministic Assertion |
| INV-5 | unit | Deterministic Assertion |
| INV-6 | linter | Deterministic Assertion |
| INV-7 | unit | Deterministic Assertion |
| INV-8 | unit | Deterministic Assertion |
| INV-9 | unit | Deterministic Assertion |
| INV-10 | unit | Deterministic Assertion |
| INV-11 | unit | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

Run from the repository root, in this order. No step uses the network.

| Command | What it covers |
| :--- | :--- |
| `cargo fmt --all -- --check` | Format |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lints, native (INV-6) |
| `cargo clippy -p wasm_bridge --target wasm32-unknown-unknown --all-targets -- -D warnings` | Lints, `wasm32` (INV-6) |
| `cargo test -p wasm_bridge --no-fail-fast` | The dispatch core, native: every rule of §2.3 to §2.8 on small scenarios, hostile input to every method, and the three-round game (G-9) |
| `cargo test -p wasm_bridge --target wasm32-unknown-unknown` | The real exports under Node, and the three-round hash on `wasm32` (INV-1, INV-7) |
| `cargo test --workspace --no-fail-fast` | The rest of the workspace |
| `cargo run -p xtask -- check` | Generated types and `PROTOCOL_ABI_VERSION` are current |
| `cargo tree -p wasm_bridge --target wasm32-unknown-unknown -e normal` | No `schemars` or `ts-rs` in the `.wasm` |
| `pnpm -r run build` | All packages, this one included |
| `pnpm --filter @open-hex/wasm-bridge run test` | `node --test` on `dist/nodejs`: wrapper, version check, trap and fresh instance, policy, and the orchestrator's transport over the package (G-10) |
| `pnpm -r run test` and `pnpm --filter @open-hex/llm-orchestrator run lint` | The other packages with the new version constant |

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The story of G-1 in Node | The script loads the real pack, starts a match, makes a legal and an illegal order, lets the AI play, saves and loads inside a turn with equal hashes, then plays a whole AI game to its victor and steps through its replay. Times and sizes of G-2 to G-8 are printed. The save of the finished game is kept for the browser trial. | Agent, command line | Release build; files in a scratch directory. |
| The same in a browser, once in a page and once in a worker | `initWasm`; scenario load; match start; a `FowView` and render data read, and a second render read that receives no unchanged chunk; a human order; an AI power turn; a save with an open-turn draft and its load; one replay step from the finished save; `free()` and then a fresh instance that works. Zero console errors and page errors. Times of G-2 to G-8 from the worker. | Agent, the desktop app's browser pane | See the boundary below. |
| The package builds offline (G-11) | The build from empty `dist/` directories succeeds with networking disabled for the process. | Agent, command line | The tools of §2.9.3 installed beforehand. |

**Safety boundary of the browser trial.** The server listens on 127.0.0.1 only and serves a scratch copy of the trial page, the package output, the pack archive and the finished save. The page makes no request to another host, and the network list of the pane is read to confirm it. No account, credential or personal file is used. The trial runs in a tab of its own in the browser pane and uses neither the desktop's mouse and keyboard nor another browser. Afterward the tab is closed, the server is stopped by the process identifier it was started with, and the scratch directory is deleted.

#### 4.3.4 What the Build Tries First

Each answer can change this design, so it comes before the rest of the build:

1. **A fresh instance.** The glue code for the web returns early once it is initialized, and the code for Node makes its instance at import. Find how the wrapper makes a second instance with new linear memory on both, also after a trap.
2. **Save and load on `wasm32`.** Time and peak memory for the 54 MB body of a whole game, in Node and in the browser (G-6, G-8).
3. **Render data.** JSON size and time for the whole map and for a screen-sized viewport (G-3).
4. **`wasm-pack` without downloads.** The two assumptions of §2.11, with networking disabled.
