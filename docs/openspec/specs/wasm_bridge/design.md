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
2. The message set that exists, the `EngineTransport` envelope of `tactical_executor`, covers orders and views. It has no message for render data, saves, turn bundles, replays, scenario data or the Standard AI. Its shared host answers the envelope but cannot serve a recorded match alone: among other gaps (§2.3.1), it ends a turn without an idempotency key, which a recorded match refuses.
3. The architecture brief and the verified code disagree. The brief gives `initWasm(): Promise<void>` and `abi_version()`; the verified consumer in `packages/llm-orchestrator/src/browser/types.ts` needs an instance with `abiVersion()`, `handleRequest()` and `free()`. The brief lists five messages; that consumer sends thirteen. The brief permits code generation on four crates only and also asks this cut for a generated `ScenarioSummaryDto`. This design follows the verified code and supersedes the brief on these three points. It departs from the brief on three more. The brief asks for async-wrapped entry points; here only `initWasm` is asynchronous and the methods are synchronous, because the orchestrator's transport wraps its own calls. The brief asks for header structs exported by `wasm-bindgen`; here the header data of `match_protocol` leaves as JSON DTOs, so that one wire rule covers every value (§2.2.2). The brief asks for `RenderSlice` DTOs; here render data is `RenderDataDto`, made of the parts of `RenderSlice`, because `fog_of_war` lets no other crate build a `RenderSlice`.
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
| G-8 | Long sessions do not fill memory | Ten cycles of load scenario, start, one AI round, save, load, close, run in a fresh instance (§2.2.1): linear memory after cycle 10 is at most 5% above its size after cycle 3, and at most 1 GiB. Twenty cycles of fresh instance, load scenario, start, one AI round, retire (§2.2.1), judged in Node with garbage collection forced between cycles: the resident memory of the process after cycle 20 is at most 256 MiB above its value after cycle 5. |
| G-9 | The same game as native | A three-round game with seed 1939 through `playStandardAiTurn` ends with the state hash `AI_THREE_ROUND_STATE_HASH` that `europe_atlantic_harness` records. |
| G-10 | The orchestrator works unchanged | `createWasmEngineTransport` of `@open-hex/llm-orchestrator`, given this package's transport module (§2.2.1) through its existing option `wasmModule`, plays a power turn without a change to the orchestrator's source, and recovers after a trap. The check lives in this package's tests. The trap is simulated at the wrapper's boundary to the raw module, by an exception of the class `WebAssembly.RuntimeError` thrown in the middle of a match after several orders. The transport then makes a real fresh instance, its `restoreSession` callback loads the scenario and the save kept before, and the state hash after recovery equals the hash at that save. When a model call fails, the orchestrator receives the Standard AI's orders through the ready policy (§2.5.3), and after `saveMatch` and `loadMatch` the staff's dispatches and memory banks read back equal. |
| G-11 | The package builds offline | With the tools of §2.9 installed and the dependencies fetched, the build makes both outputs with no network access. |

Known figures behind the targets, all for `wasm32` under Node: scenario load about 220 ms; one side's view about 12 ms; AI power turn median 0.23 s, worst 1.16 s. Native figures: the body of a save is 54 MB of JSON and 0.7 MB compressed; save 0.22 s, load 0.55 s; a replay keyframe about 3.4 MiB. Not measured yet: any browser figure, save and load on `wasm32`, the size of render data, and the memory kept across fresh instances (the 256 MiB of G-8 is a guess). §4.3.4 says what the build tries first.

### 1.4 References & Terminology

* **Instance:** one WebAssembly instance with its own linear memory, and the object that `initWasm` returns for it.
* **Linear memory:** the memory of a WebAssembly instance. It can grow and never shrinks.
* **Trap:** a WebAssembly fault that stops a call. JavaScript sees it as an exception (§2.7.2).
* **Envelope:** the JSON requests and responses of `EngineTransportRequest` and `EngineTransportResponse`.
* **Memory bank:** a stored piece of a language-model staff's memory for one power, saved with the match. Its type is `MemoryEnvelope`; it is not an envelope.
* **Live match:** the one match being played in an instance, a `match_protocol::MatchSession`.
* **Replay:** a read-only view of a finished match, a `match_protocol::ReplaySession`.
* **Power turn:** the turn of one major power. A **round** is one power turn of every major power.
* **Stages of a power turn** (`TurnExecutionStage` of `fog_of_war`): the turn starts (`TurnStart`). `begin_stage2` enters the **strategic stage** (`Stage2Strategic`), in which production, research and decisions are ordered, units can be reassigned between commands, and the map is frozen. `finish_stage2` leaves it for the **operational stage** (`LiveExecution`), in which theaters are planned and units act. `end_turn` closes the turn; it is refused during the strategic stage. The strategic stage can be left out: an order given at the start goes straight to the operational stage, after which `begin_stage2` is refused.
* **Stage 2 validation view:** what the orders of the strategic stage are checked against (`Stage2ValidationView`): the frozen map of the turn's start, kept up to date with what the orders already applied in that stage have spent and changed.
* **`turn_seq` and turn numbers:** closed power turns are numbered from 1, as `match_protocol` defines it (`CommittedTurnRecord.turn_seq`). `MatchStatusDto.turn_seq` is the number of turns closed so far, 0 in a new match; the power turn being played has the number `turn_seq + 1`. `turn` in the envelope is the round, a different number. Each use takes:
    * the key of a turn (§2.3.3): the number of the turn being closed;
    * `StandardAiTurnDto.turn_seq`: the number of the turn it played;
    * `exportTurnBundle(turnSeq)`: 1 to the current `turn_seq`, and in "ended, not sealed" also the won turn, `turn_seq + 1` (§2.3.2);
    * a replay position: the number of closed turns applied, from 0 to `latest_turn_seq`;
    * the `turn_seq` of a draft: that of its boundary;
    * `StaffDispatchDto.turn_seq`: the number of the turn it was made in, which is `turn_seq + 1` for the turn being played.
* **Closed turn:** a power turn recorded in the match's hash chain. A turn is closed by ending it, or by a terminal seal when the match was won inside it. A **sealed** match is one that has ended and whose last turn is closed (§2.3.2).
* **Clean boundary:** the moment between two power turns, with nothing recorded of the next one. `match_protocol` can save only there.
* **Open turn:** the current power turn once it has at least one step or a stored staff dispatch.
* **Local side:** a side whose powers are played on this host, by a person, the Standard AI or a language-model staff.
* **Chunk:** a block of 16 x 16 hexes, the unit in which render data is cached.
* **View epoch:** a number that changes when revisions start anew (§2.4.1).
* **Open-turn draft:** the steps of the open turn, kept in a save beside the clean boundary.
* **Turn bundle:** one closed power turn as JSON, for play by e-mail (PBEM).
* **DTO:** a type whose JSON form crosses the boundary. A **root DTO** is one that `xtask` exports by name, together with the types it contains.
* **`CINV-` and `RSK-` identifiers:** the core invariants and the triage rows of `docs/openspec/architecture_brief.md`.
* **Machine 1:** two machines build this project in parallel. Machine 1 is the one that does not build this cut; it owns `match_protocol`, `turn_engine` and `campaign_and_events`, which this cut may not edit.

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
| `PROTOCOL_ABI_VERSION` | **Changes**, because the set of exported types grows. The generated files change on every machine at once; an older client and a newer module refuse each other. `@open-hex/llm-orchestrator` compares the version in a CLI session file for equality, so sessions saved before the change are refused; its stdio transport checks the host's version, so `open-hex-stdio-host` must be rebuilt. There is no migration, because nothing has been released: old CLI sessions are started anew. Saves and turn bundles of `match_protocol` are not affected, because their headers carry `match_protocol`'s own versions and not this one. |
| `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js` | The pinned digest in `EXPECTED_ABI_DIGEST` takes the new value. |
| Root `Cargo.toml`, `Cargo.lock`, `pnpm-lock.yaml`, `.gitignore` | The crate joins the members and default members, `js-sys` joins the workspace dependencies, and `packages/wasm-bridge/dist/` is ignored. |
| `@open-hex/llm-orchestrator` | None; this cut does not edit it. It declares this package as an optional peer dependency, so its bare import can resolve only inside a package that depends on both packages (`web_client` in Cut 16). This package's tests give it the transport module of §2.2.1 through its existing option `wasmModule`. |

### 2.2 Public Interface: Module and Instance

#### 2.2.1 `initWasm`

`initWasm(options?: InitWasmOptions): Promise<WasmBridgeInstance>` is the one entry point, the same on the web and in Node (RSK-094).

| Option | Type | Meaning |
| :--- | :--- | :--- |
| `forceFreshInstance` | `boolean`, default `false` | `true`: make a new WebAssembly instance with new linear memory, make it the current one and retire the former one (below). |
| `wasmLocation` | `string` or `URL`, optional | Where the `.wasm` file is, as a URL or, in Node, a file path. Without it the wrapper takes the file beside its own build output. The location last given is used for later instances too. |

Rules:

* **One live instance.** There is one live instance per JavaScript context, the current one. Without `forceFreshInstance`, `initWasm` returns it when it is neither dead nor freed, and otherwise makes a new one. Calls that overlap share one creation.
* **Retiring.** Making a fresh instance retires the former one: it is freed when it is not dead, the wrapper drops every reference to its module instance and memory so that the engine can reclaim them, and every later call on the former object except `free()` throws (`INSTANCE_FREED`, or the dead-instance error when it was dead). The wrapper drops the same references after `free()` and after a trap.
* **Ownership.** The caller that made an instance with `initWasm` owns it and is the only one that should call its `free()`.
* **Transport module.** The main entry also exports `createTransportModule(): WasmBridgeModule`, a module object made for the orchestrator's option `wasmModule`. Its `initWasm(options)` resolves to a borrowed handle on the current instance of this JavaScript context, making one when there is none. `abiVersion()` and `handleRequest()` pass through. The handle's `free()` only detaches the handle: later calls on that handle except `free()` throw `INSTANCE_FREED`, while the instance and its match stay alive. With `forceFreshInstance: true` it makes a fresh current instance as the option says and returns a handle on that one. A handle stays on the instance it was made on: after a fresh instance has retired that one, its calls throw as above. A client that shares one instance between its own calls and the orchestrator must give the orchestrator this module; shutting the transport down then never ends the person's match. The plain `initWasm` still fits the orchestrator's declared contract for a caller that lets the orchestrator own the instance.
* **Version check.** Before it hands out an instance, `initWasm` compares `abiVersion()` with `PROTOCOL_ABI_VERSION` of `@open-hex/protocol-types`. When they differ it rejects with `ABI_MISMATCH`, whose details carry both values in `module_abi_version` and `types_abi_version` (§2.7.2), and frees what it made (RSK-126).
* A file that cannot be fetched, compiled or instantiated rejects with `MODULE_LOAD_FAILED`.

#### 2.2.2 Rules for every method

* **Synchronous.** Every method of an instance runs to its end before it returns. An instance has no threads and starts no worker; the thread that made it is the only one that can use it (RSK-004).
* **Values.** Structured values cross the WebAssembly boundary as JSON text. `handleRequest` takes and returns that text itself, and a turn bundle crosses as opaque JSON text in both directions: `exportTurnBundle` returns it and `importTurnBundle` takes it. Every other structured value is taken and returned parsed, typed by `@open-hex/protocol-types`; `importTurnBundle` returns a parsed report like every other typed method.
* **Bytes.** Binary values are `Uint8Array` copies, in both directions. A caller never receives a view into linear memory.
* **Numbers.** A 64-bit value crosses as a string: a match seed as 16 lower-case hexadecimal digits (`MatchSeedHex`), other unsigned 64-bit counts as decimal digits. Signed 64-bit figures of a scenario cross as `SafeI64`, a JSON number within JavaScript's safe range.
* **Field names** are in snake_case. Unknown fields are refused. An optional field may be absent or `null` in a request and is always present, as a value or `null`, in an answer.
* **Errors.** `handleRequest` answers a failure with the envelope's `error` response; every other method throws a `WasmBridgeError`. A dead, freed or retired instance is the exception: there `handleRequest` throws as the other methods do, `InstanceDeadError` on a dead instance and a `WasmBridgeError` with `INSTANCE_FREED` on a freed or retired one (§2.7.2).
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

**`match_id`.** `startMatch` passes `match_id` to `match_protocol`, which accepts 1 to 128 characters of `A-Z a-z 0-9 . _ -` and refuses text that looks like a credential. It is required when not every playable side is local: without it `startMatch` then fails with `INVALID_REQUEST`, because two matches with one seed would pass each other's identity checks. In a match in which every playable side is local it may be left out, and the bridge uses `match-` followed by the 16 digits of the seed.

#### 2.2.6 Views and render data

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `getRenderData(request: RenderDataRequestDto)` | `RenderDataDto` | §2.4. `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`, `SIDE_NOT_LOCAL`, `FOW_ERROR`. |
| `getObserverView(source: "live" \| "replay")` | `ObserverView` | The whole map without fog. For `live` only once the match has ended and is sealed (§2.3.2). `FOW_ERROR` with `OBSERVER_NOT_ALLOWED` before that; `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`. |
| `getReplayFowView(sideId: string)` | `FowView` | One side's view at the replay's position. `REPLAY_NOT_OPEN`, `FOW_ERROR`. |

`web_client`'s screen at the end of a match and its replay viewer use `getObserverView` and `getReplayFowView` for their side panels. The map itself is drawn from `getRenderData`.

#### 2.2.7 Standard AI

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `playStandardAiTurn(request: StandardAiTurnRequestDto)` | `StandardAiTurnDto` | Plays and closes the active power's turn (§2.5.1). `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_ENDED`, `STANDARD_AI_ERROR`, `MATCH_PROTOCOL_ERROR`. |
| `planStrategicFallback(request: StrategicFallbackRequestDto)` | `StrategicFallbackDto` | Changes nothing in the match. `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_ENDED`, `NOT_ACTIVE_TURN`, `FOW_ERROR`, `ENGINE_ERROR`. |
| `planTheaterFallback(request: TheaterFallbackRequestDto)` | `TheaterFallbackDto` | Changes the match: it applies the theater's garrison actions as recorded steps. It is not a preview. A repeated call for the same theater in one power turn returns the kept result and applies nothing (§2.5.2). `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_ENDED`, `NOT_ACTIVE_TURN`, `FOW_ERROR` (with `STAGE_VIOLATION` during the strategic stage), `MATCH_PROTOCOL_ERROR` (the boundary save could not be made), `ENGINE_ERROR`. |

#### 2.2.8 Save and load

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `prepareSave()` | nothing | Makes the boundary save of §2.6.1 when it is missing and the match is at a clean boundary; otherwise does nothing. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`. |
| `saveMatch()` | `Uint8Array` | A save file, at any moment of a match except as §2.3.2 and §2.6.2 say. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`, `DRAFT_TOO_LARGE`. |
| `inspectSave(save: Uint8Array)` | `SaveSummaryDto` | Reads the headers only and needs no scenario. `SAVE_FORMAT_INVALID`, `MATCH_PROTOCOL_ERROR`. |
| `loadMatch(save: Uint8Array, request: LoadMatchRequestDto)` | `LoadMatchReportDto` | Replaces the live match. `SCENARIO_NOT_LOADED`, `SAVE_FORMAT_INVALID`, `SIDE_NOT_LOCAL` (§2.6.3), `MATCH_PROTOCOL_ERROR` (among them `SCENARIO_MISMATCH` when the loaded scenario is another one). |

#### 2.2.9 Turn bundles

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `exportTurnBundle(turnSeq: number)` | `string` | The bundle of a closed turn as opaque JSON text; the won turn of an unsealed match is sealed first (§2.3.2). Until the match has ended and is sealed only turns of local sides. `MATCH_NOT_OPEN`, `SIDE_NOT_LOCAL`, `MATCH_PROTOCOL_ERROR`. |
| `importTurnBundle(bundleJson: string)` | `ImportTurnBundleReportDto` | Applies the next turn of the match, or reports that this turn was already applied. Needs a clean boundary. `MATCH_NOT_OPEN`, `MATCH_PROTOCOL_ERROR`. |

#### 2.2.10 Replay

| Method | Result | State change and errors |
| :--- | :--- | :--- |
| `openReplayFromMatch(request: OpenReplayRequestDto)` | `ReplayStatusDto` | Opens the replay of the live match once it has ended and is sealed (§2.3.2), at turn 0. Replaces the open replay. `MATCH_NOT_OPEN`, `REPLAY_NOT_FINISHED`, `MATCH_PROTOCOL_ERROR`. |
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
| `setMemoryEnvelope(sideId: string, memoryBank: MemoryEnvelope)` | nothing | Stores one memory bank of a local side's power. The same errors. |
| `getStaffRecords(request: StaffRecordsRequestDto)` | `StaffRecordsDto` | The dispatches and memory banks of one side. Live: a local side; any side once the match has ended and is sealed (§2.3.2). Replay: any side. `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN`, `SIDE_NOT_LOCAL`. |

### 2.3 The Envelope over a Recorded Match

#### 2.3.1 Requests

The wire types are those of `tactical_executor`, unchanged. The bridge's answers equal those of `tactical_executor`'s `EngineTransportHost` for the same engine state, except where this section states a bridge rule (RSK-037). For every request that needs no bridge rule, the bridge delegates to that host over the session's recording engine (`MatchSession::recording_engine_mut`) when that builds; the build settles this early (§4.3.4), and otherwise the bridge serves those requests itself. Plain reuse of the host is not enough:

* it owns its engine and gives no mutable access to the session, which the typed methods need;
* it ends a turn without a key;
* it knows no local sides;
* it does not seal a won match;
* it keeps a count of the actions of the strategic stage that is lost when it is built anew over a recorded or loaded session.

Whichever way is built, the conformance check of §4.3.1 holds the answers equal. Only the points below are particular to the bridge.

| Request | Behavior in the bridge |
| :--- | :--- |
| `init_match` | Checks the version, decodes the base64 archive, and then does exactly what `loadScenario` and `startMatch` do, as one step that either succeeds or changes nothing. There is one loader (RSK-128). The limit of 23 MiB for a decoded archive stays; `loadScenario` has the larger limit of `scenario_schema`. All playable sides become local, because the request has no field for them. A source `directory_path` is answered with `UNSUPPORTED_OPERATION`. |
| `get_state_summary` | Carries `role_topology`, the tree of staff roles. |
| `get_fow_view`, `get_theater_fow_slice`, `get_turn_logs` | Without `side_id`, the active side. A side that is not local is answered with `INVALID_REQUEST`. |
| `begin_stage2`, `finish_stage2`, `get_stage2_delta_summary`, `validate_action`, `apply_action`, `execute_theater_plan`, `end_turn` | Refused with `INVALID_REQUEST` while the active side is not local. Each change is recorded as a step of the match. |
| `end_turn` | Closes the turn with the bridge's key (§2.3.3). During the strategic stage: `ENGINE_ERROR` with the fog-of-war code `STAGE_VIOLATION`. After the match has ended: the rule below. |
| `shutdown` | Closes the live match and the replay and answers `shutdown_ack`. The instance stays usable. |

**A side that is not local.** While the active side is not local, every envelope request that changes the match or reads the private data of a side that is not local is refused with `INVALID_REQUEST`. `init_match` and `shutdown` replace or close the whole match and read nothing of it, so this rule does not refuse them.

**After the end.** Once the match has ended, every envelope request that would change it (`begin_stage2`, `finish_stage2`, `apply_action`, `execute_theater_plan`, `end_turn`) is answered with `ENGINE_ERROR` and the fog-of-war code `MATCH_ENDED`, before the executor is called. This rule comes before the local-side rule. The orchestrator treats that code as a victory inside the turn. It is a stated difference from the shared host, which answers `execute_theater_plan` after the end with `TACTICAL_ERROR` and no code.

**A refused `end_turn`.** An `end_turn` through the envelope that the engine refuses while the session stays sound leaves the turn open and unchanged, and the error says why (for example `STAGE_VIOLATION`: leave the strategic stage first). The person can go on. Only `playStandardAiTurn` has the stronger rule of §2.5.1.

A request that is not JSON, or not one of the requests, is answered with `INVALID_REQUEST`. A request text over 32 MiB is answered with `FRAMING_LIMIT_EXCEEDED`.

#### 2.3.2 The bridge closes a match that is won inside a turn

When a step gives the match a victor inside a turn, the bridge closes that turn with `seal_terminal_turn` before the call returns. This holds for every method that can apply a step. The orchestrator sends no `end_turn` after such a victory, so nobody else would close it.

If the seal itself fails, the call that applied the winning step still returns its normal answer (the error path of §2.5.1 point 5 apart), and the match is **ended, not sealed**: `victor` is set and `MatchStatusDto.sealed` is `false`. In this state:

* Reads of local sides work, and no orders are taken.
* Reads that cross sides wait for the seal: the observer view, observer render data, and another side's views and records are refused. Observer reads answer `FOW_ERROR` with `OBSERVER_NOT_ALLOWED` and do not try the seal.
* `saveMatch`, `exportTurnBundle` of the won turn and `openReplayFromMatch` try the seal again first, and fail with `MATCH_PROTOCOL_ERROR` when it fails again.
* `getMatchStatus` is a pure read and does not retry.

#### 2.3.3 Idempotency keys

The key of a turn is `turn-` followed by the number of the turn being closed (§1.4), in decimal. It is unique among the turns closed by this bridge, and a turn played again after a load gets the same key. Two different versions of one turn therefore conflict at the other player's host instead of both being accepted.

A save or bundle made by a host that forms keys in another way could hold a key that this bridge forms later. Closing that turn then fails, and fails again on every retry, with `MATCH_PROTOCOL_ERROR` and the code `IDEMPOTENCY_CONFLICT`; inside the envelope this is `ENGINE_ERROR` (§2.7.2), and a terminal seal fails as §2.3.2 says. In this release the bridge is the only host that closes turns of `match_protocol` (§3.3).

#### 2.3.4 A damaged session

An engine fault can leave the session unusable ("poisoned"). Before the failing call returns, the bridge restores the last clean boundary with `recover_last_clean_turn`. The open turn is lost, the view epoch changes, and the error says so: `turn_discarded` is `true` in a `BridgeErrorDto`, and the message of an envelope error says that the open turn was discarded. When the restore fails too, the bridge closes the match and sets `match_closed`; the client then loads its last save. No later call ever meets a poisoned session.

A program does not learn this from message text, which is for a developer's log only. After any envelope error a client that had a match open calls `getMatchStatus()`. A thrown `MATCH_NOT_OPEN` means that the match was closed. A `view_epoch` higher than the one the client held when it sent the request means that the open turn was discarded.

When the same turn is discarded a second time, or closing it fails again after a restore, the client must stop retrying: the match cannot continue from this boundary, and the client offers an earlier save.

### 2.4 Render Data

#### 2.4.1 Revision-cached chunks

The bridge sends whole chunks and leaves out those that the caller already holds (RSK-047). The caller names a viewport, a rectangle of hexes, and the chunks it holds with their revisions. The reply names every chunk in the viewport and contains only those whose revision differs.

* **Cache key.** A chunk is cached under the view epoch, the source, the viewer, the chunk's identifier and its revision. Revisions are counted per viewer, so chunks of one viewer say nothing about another's.
* **View epoch.** A whole number that starts at 1 in each instance and rises with every started or loaded match, every restore of §2.3.4, every opened replay and every applied turn bundle. It is needed because those operations start revisions again at 1 (an applied bundle does so when the session rebuilds its engine), and an old chunk would then look current. When the epoch in the request is not the one of the source, the bridge ignores the held chunks and sends all. An epoch means nothing in another instance: a client must drop its cache with the instance.
* **Revisions** come from `fog_of_war`, which raises a chunk's revision when anything drawn in it changes for that viewer (RSK-046).
* **Strategic stage.** Between `begin_stage2` and `finish_stage2` the map of the active side is frozen, and a read for the other side fails with `STAGE_VIOLATION`.

#### 2.4.2 Types

`RenderDataRequestDto`

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `source` | `live` or `replay` | Which slot to read. |
| `viewer` | `{ "kind": "side", "side_id": SideId }` or `{ "kind": "observer" }` | A live match allows a local side, and the observer only once it has ended and is sealed (§2.3.2). A replay allows any viewer. |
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

The first read after a change pays for the refresh of that viewer's visibility in `fog_of_war`, which covers the whole map once; further reads before the next change do not. A client that pans or redraws without a change must use its cache and not call the bridge in every frame.

### 2.5 Standard AI

#### 2.5.1 A whole power turn

`playStandardAiTurn` is for a computer opponent. It plays the active power with `play_power_turn` and closes the turn, so a client cannot leave it half done:

1. The match seed is the session's. The prior standing orders are those of the request; an object that cannot be read as a standing-order summary counts as none.
2. Success without a victor: the bridge ends the turn with its key.
3. Success with a victor: the bridge seals the turn (§2.3.2) and does not end it.
4. An error of the AI other than "the match has ended": the steps already applied stay. The bridge leaves the strategic stage when the turn is still in it, ends the turn once (or seals it when those steps won the match), and the result carries `ai_error`. The AI is not called again in that turn.
5. If the turn cannot be closed after such an error, the bridge throws `STANDARD_AI_ERROR`. If a turn that the AI finished without error and without a victor cannot be ended, among other causes by the key conflict of §2.3.3, it throws `MATCH_PROTOCOL_ERROR`. Before either throw, it restores the clean boundary as in §2.3.4 when the session is poisoned (`turn_discarded`), and otherwise closes the match (`match_closed`).

**After the call the match is never left with a turn that still takes orders.** Whether the call returns or throws, the match is at a clean boundary, has ended (sealed, or "ended, not sealed" of §2.3.2), or is closed.

The AI is deterministic and fails again at the same boundary. After `turn_discarded`, or after loading its last save when the match was closed, a client must not repeat the call for that turn; it passes the turn without orders by `end_turn`.

The turn may already be open: the AI plays from any stage.

`StandardAiTurnRequestDto` has the one optional field `prior_standing_orders` (`StandingOrderSummaryDto`). A caller that plays all powers with the Standard AI leaves it out. To keep orders of a language-model High Command in force for their three rounds, the caller passes that summary again in each turn.

`StandardAiTurnDto`

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `side_id`, `major_power_id`, `turn` | `SideId`, `MajorPowerId`, `u32`, as in the envelope | Whose turn, which round. |
| `turn_seq` | `u32` | Number of the turn that was played; it is closed unless its seal failed (§2.3.2). |
| `actions_applied` | `u32` | Actions that took effect, stage changes not counted. |
| `dropped_candidates`, `degraded_objectives`, `theaters_executed`, `units_without_orders` | `u32`, `null` after an AI error | Counts of `PowerTurnReport`. |
| `land_contact` | `bool`, `null` after an AI error | The power was at war and had an enemy hex in reach. |
| `standing_orders` | `StandingOrderSummaryDto` or `null` | What the AI ordered its theaters to do. |
| `end_turn` | `EndTurnWireResult` or `null` | The result of ending the turn, with the event log and combat reports of the side that played. `null` when the match was won inside the turn. |
| `ai_error` | `{ code: StandardAiErrorCode, message: string }` or `null` | Point 4. |
| `status` | `MatchStatusDto` | The match afterward. |

Everything in this report belongs to the side that played (§2.8).

#### 2.5.2 Planners for the orchestrator's fallback

When a language model fails, `@open-hex/llm-orchestrator` asks a `FallbackPolicy` for orders. It owns the stages, the executor calls and the end of the turn, so it needs plans and not a whole turn. Two methods use the three planners of `standard_ai`. `planStrategicFallback` changes nothing. `planTheaterFallback` changes the match: it applies the theater's garrison actions as recorded steps, so it is not a preview.

| | `planStrategicFallback` | `planTheaterFallback` |
| :--- | :--- | :--- |
| Request fields | `side_id: SideId`, `major_power_id: MajorPowerId`, `turn: u32`, `prior_standing_orders?: StandingOrderSummaryDto` | the same and `theater_command_id: CommandNodeId` |
| During the strategic stage | Plans strategic actions on the current Stage 2 validation view, which shows what the orders already applied in this stage have spent. Then plans directives on the same view. | Refused with `FOW_ERROR` and the code `STAGE_VIOLATION`. |
| Outside it | Returns no actions and only plans directives, on the active side's current view. The orchestrator calls it this way when it has no directives in the operational stage. | Plans the theater. |
| Result fields | `actions: TurnAction[]`, `standing_orders: StandingOrderSummaryDto` or `null`, `planner_error` or `null` | `plan: TheaterPlanBundle` or `null`, `garrison_actions_applied: u32`, `garrison_actions_refused: u32`, `planner_error` or `null`, `match_ended: bool` |

`planner_error` has the shape of `ai_error`: `{ code: StandardAiErrorCode, message: string }` or `null`.

Rules:

* A request whose side, power or turn is not the active one fails with `NOT_ACTIVE_TURN`.
* **One directive plan per power turn.** The first theater call of a power turn outside the strategic stage makes the directive plan. The bridge keeps it, with the view it was made on, and uses both for every theater of that turn.
* **Idempotent within a power turn.** The bridge keeps each theater's result. A repeated `planTheaterFallback` call for the same theater returns the kept result and applies nothing. The kept results are dropped together with the directive plan and its view when the turn is closed, restored or loaded.
* Each directive goes to the theater planner exactly as the directive planner returned it.
* **Garrison actions.** Before it returns, `planTheaterFallback` validates and applies the theater's garrison actions, because the orchestrator's result type has no field for them. Refused ones are counted and dropped. Applied ones are steps of the match. They are missing from the orchestrator's own list of committed actions, so a client must restore a match from a save of the bridge and never from that list.
* **A planner error is a result, not a failure.** It fills `planner_error`. A failed strategic planner gives no actions; a failed directive planner gives `standing_orders: null` and, for a theater, `plan: null`; a failed theater planner gives `plan: null`.

#### 2.5.3 The ready policy

`@open-hex/wasm-bridge/fallback-policy` exports `createStandardAiFallbackPolicy(options: StandardAiFallbackPolicyOptions): FallbackPolicy`.

| Option | Type | Meaning |
| :--- | :--- | :--- |
| `currentPlanner` | function returning a `StandardAiPlanner` or a promise of one | Asked on every call, so that the policy follows a fresh instance after a trap. In the instance's own thread, a call of `initWasm` serves. |
| `trivialPolicy` | `FallbackPolicy` | The orchestrator's `createDefaultFallbackPolicy("hold")`, passed in by the caller. |

`StandardAiPlanner` is the pair of planner methods, whose results may also be promises. An instance is one; so is a client's proxy to an instance in a worker, although the orchestrator's WASM transport cannot use such a proxy (§2.9.2).

| Seam call | What the policy returns |
| :--- | :--- |
| `policyId`, `theaterFallbackMode` | `standard_ai`, `hold`. |
| `resolveStrategicFallback` | The bridge's actions, and its standing orders as `standingDirectives`. With `standing_orders: null`: the trivial policy's directives and the bridge's actions. |
| `resolveTheaterFallbackPlan` | `generated_plan` with the plan. With `plan: null`: `policy_mode` with `hold` and no prior plan, so the executor holds that theater. |
| `resolveTheaterFallbackPlan`, when the bridge answers `match_ended: true` | `policy_mode` with `hold`, whatever the plan. The orchestrator's next changing request is then answered with `MATCH_ENDED` (§2.3.1), which it treats as a victory inside the turn. |
| Either, when the planner throws a `WasmBridgeError` whose details have `turn_discarded` or `match_closed` | A failed `OrchestratorResult` that is not retryable, so the orchestrator stops that turn. |
| Either, on any other throw, a dead instance included | The trivial policy's result. After a dead instance the orchestrator notices it at its next request and starts its own recovery. |

The policy never throws.

The policy sends standing orders that the orchestrator passes as `prior_standing_orders`: for `resolveTheaterFallbackPlan` the `standingDirectives` of its input; for `resolveStrategicFallback` the `active_standing_directives` of the `strategicBank` in its input, or none when that is `null`. It ignores the seed the orchestrator passes; the bridge uses the session's.

The package names `@open-hex/llm-orchestrator` as an optional peer dependency and imports only types from it (RSK-090). The dependency in the other direction is optional too, so neither package needs the other at run time. In the workspace, the development dependency of §2.9.3 makes the orchestrator build first.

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
| A restore of §2.3.4 | Dropped. It is made again from the restored session when next needed. |

A client should call `prepareSave` when a person's turn begins, so that the first order does not wait. When the boundary save cannot be made, the step that needed it is refused and nothing changes. Until a match has ended, an open turn therefore always has its boundary save, and `saveMatch` never lacks one.

#### 2.6.2 Save file

`saveMatch` at a clean boundary, which includes a sealed match, returns the container as it is. With an open turn of a match that has not ended it returns:

| Bytes | Content |
| :--- | :--- |
| 4 | The ASCII text `OHWB` |
| 2 | Format version, unsigned, little-endian: 1 |
| 4 | Length of the draft in bytes, unsigned, little-endian, at most 16 MiB |
| as given | The draft, JSON in UTF-8 |
| the rest | The container of the clean boundary |

The draft has the fields `match_id`, `turn_seq` (that of the boundary), `steps` (the session's pending steps), `staff_dispatches` and `memory_envelopes` (what was stored since the turn opened). To a client the whole file is opaque (RSK-125). `loadMatch` and `openReplayFromSave` accept both forms, so a container from another host of `match_protocol` loads too. A draft over the 16 MiB limit is not written: `saveMatch` fails with `DRAFT_TOO_LARGE`, the match is unchanged, and the client ends the turn and saves at the boundary.

#### 2.6.3 Loading

1. The container is decoded and verified by `match_protocol`.
2. The draft must belong to it: equal `match_id` and `turn_seq`. Otherwise `SAVE_FORMAT_INVALID`.
3. A draft belongs to the side that is active at the save's boundary. When that side is not among `local_sides`, the load is refused with `SIDE_NOT_LOCAL`, unless `discard_draft` is set.
4. Each step is validated and applied in order; one that no longer applies is counted and skipped. Then the dispatches and memory banks are stored in the same way.
5. Only then does the new match replace the old one. An error in steps 1 to 3 leaves the old match open.

`LoadMatchRequestDto` has `local_sides: SideId[]` (required; a save does not name them) and `discard_draft` (`bool`, default `false`). With `discard_draft` the draft is not read and the match starts at the clean boundary, which also rescues a save whose draft is damaged.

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
| `sides` | list of `{ side_id: SideId, playable_side: PlayableSide or null }`; `null` is a neutral side |
| `major_powers` | list of `{ major_power_id: MajorPowerId, side_id: SideId, initial_belligerent: bool }` |
| `has_assets` | `bool` |
| `warnings` | list of `{ kind: "unknown_sprite_key", section: string, index: u32 }` |

Whether a power can be played follows from its side's `playable_side`.

**`ScenarioReferenceDto`**, the public data a screen needs to explain what it shows. It is constant for a scenario.

| Field | Entries |
| :--- | :--- |
| `nations` | `{ nation: NationId, side_id: SideId, controlling_major_power_id: MajorPowerId or null, capital_hex: HexCoord, spawnable_midgame: bool }`, in identifier order; these are values at the start |
| `ground_unit_types` | `{ unit_type_id: UnitTypeId }` and every field of `GroundUnitTypeDef` |
| `naval_unit_types` | `{ unit_type_id: UnitTypeId }` and every field of `NavalShipTypeDef` |
| `air_unit_types` | `{ unit_type_id: UnitTypeId }` and every field of `AirWingTypeDef` |
| `tech_tracks` | `{ tech_track_id: TechTrackId, max_tier: u8, tier_costs_ic: SafeI64[], tier_modifiers: TechTierModifiers[] }` as in `TechTrackDef` |
| `cities` | `{ hex: HexCoord, name: string }` |
| `sea_zones` | `{ sea_zone_id: SeaZoneId, name: string, adjacent_sea_zone_ids: SeaZoneId[] }` |
| `weather_zones` | `{ weather_zone_id: WeatherZoneId, name: string }` |
| `decisions` | `{ event_id: EventId, major_power_id: MajorPowerId, prompt_key: string, default_option_id: DecisionOptionId, options: [{ decision_option_id: DecisionOptionId, label_key: string }] }` for each event that asks a power to decide |

A field taken from a `Def` type keeps that type; its signed 64-bit figures cross as `SafeI64` (§2.2.2). `prompt_key` and `label_key` hold the English text itself and pass unchanged. A pack holds no display name for a nation, a unit type or a tech track; the client makes a label from the identifier. Conditions and effects of events are not exported.

**Match, save and replay:**

| DTO | Fields |
| :--- | :--- |
| `StartMatchRequestDto` | `match_seed: MatchSeedHex`, `local_sides: SideId[]` (at least one, each playable, none twice), `match_id?: string` (required when not every playable side is local, §2.2.5) |
| `MatchStatusDto` | `match_id: string`, `match_seed: MatchSeedHex`, `local_sides: SideId[]`, `turn_seq: u32`, `open_turn_steps: u32`, `sealed: bool` (the match has ended and its last turn is closed), `victor: PlayableSide` or `null`, `victory_points: { allies: SafeI64, axis: SafeI64 }` or `null` during the strategic stage, when the engine gives none, `view_epoch: u32`, `boundary_save_ready: bool` |
| `SaveSummaryDto` | `has_draft: bool`, and of the container's header `protocol_version: string`, `ruleset_version: string`, `scenario_bundle_hash: DigestHex`, `match_id: string`, `match_seed: MatchSeedHex`, `turn_seq: u32`, `victor: PlayableSide` or `null` |
| `ImportTurnBundleReportDto` | `outcome: "applied" \| "already_applied"`, `status: MatchStatusDto` |
| `OpenReplayRequestDto` | `cache_budget_bytes?: u32`, default 67,108,864 (64 MiB) |
| `ReplayMoveDto` | `{ "kind": "to_turn", "turn_seq": u32 }`, `{ "kind": "step_forward" }` or `{ "kind": "step_backward" }` |
| `ReplayStatusDto` | `match_id: string`, `turn_seq: u32`, `latest_turn_seq: u32`, `turn: u32`, `active_side: PlayableSide`, `active_power: MajorPowerId`, `victor: PlayableSide` or `null`, `state_hash: DigestHex`, `view_epoch: u32` |
| `MemoryStatisticsDto` | `linear_memory_pages: u32` (65,536 bytes each), `boundary_save_bytes: u32`, `replay_cache` or `null` with `entries: u32` and, as decimal strings, `cached_bytes`, `max_cache_bytes`, `hits`, `misses` |

Victory points are public in a live match too: the owner of every hex is public in each side's view.

**Staff records:** `StaffDispatchDto` has the fields of `match_protocol::StaffDispatchRecord`: `sequence: u32`, `turn_seq: u32`, `campaign_turn: u32`, `side_id: SideId`, `major_power_id: MajorPowerId`, `role_id: RoleId`, `stage_id: StageId`, `summary_text: string` and `provenance` (`provider_id: string`, `model_id: string`, `prompt_static_hash: DigestHex`, `schema_hash: DigestHex`, `input_tokens: u32`, `output_tokens: u32`, `cached_input_tokens: u32`, `attempts: u32`, `fallback_used: bool`, `fallback_cause: string` or `null`). `StaffRecordsRequestDto` is `source: "live" | "replay"` and `side_id: SideId`. `StaffRecordsDto` is `dispatches: StaffDispatchDto[]` and `memory_envelopes: MemoryEnvelope[]`.

**`StandingOrderSummaryDto`** is contained in the AI types and has the fields of `standard_ai::StandingOrderSummary`, which are those of the orchestrator's `StandingDirectivesSnapshot`: `side_id: SideId`, `major_power_id: MajorPowerId`, `turn: u32`, `source` (`high_command`, `carried_forward` or `fallback_synthesized`), `fallback_reason: string` or `null`, `national_intent: string` and `theater_directives`, a list of `{ theater_command_id: CommandNodeId, posture_guidance: OperationalPosture, priority: u8, objectives_summary: string, constraints: string[] }`.

#### 2.7.2 Errors

The main entry exports two error classes:

* `WasmBridgeError`, a JavaScript `Error` with the readonly field `details: BridgeErrorDto`.
* `InstanceDeadError`, a `WebAssembly.RuntimeError` with the readonly field `details: BridgeErrorDto` whose `code` is `INSTANCE_DEAD`. It has that base class because the orchestrator starts its recovery only on it: a trap in any other method is then also noticed at its next request.

What each entry point throws:

* Every method of an instance except `free()`, `handleRequest` included, throws `InstanceDeadError` on a dead instance and a `WasmBridgeError` with `INSTANCE_FREED` on a freed or retired one. A handle of the transport module does the same.
* `initWasm` rejects with a `WasmBridgeError` (`MODULE_LOAD_FAILED`, `ABI_MISMATCH`).
* Every other failure of a typed method is a `WasmBridgeError`.
* `handleRequest` answers every other failure inside the envelope.

`BridgeErrorDto` is:

| Field | Type | Filled when |
| :--- | :--- | :--- |
| `code` | bridge error code below | always |
| `message` | `string`, fixed text chosen by the program | always |
| `scenario_error` | `{ code, file: string or null, line: u32 or null, column: u32 or null, field_path: string or null }`, `code` being one of `scenario_schema`'s `ErrorCode` values; or `null` | `SCENARIO_LOAD_FAILED` |
| `fow_error_code` | `FowErrorCode` or `null` | `FOW_ERROR`, `ENGINE_ERROR` |
| `match_protocol_error_code` | the 17 codes of `MatchProtocolErrorCode`, or `null` | `MATCH_PROTOCOL_ERROR` |
| `standard_ai_error_code` | the codes of `StandardAiErrorCode`, or `null` | `STANDARD_AI_ERROR` |
| `turn_discarded`, `match_closed` | `bool` | §2.3.4 |
| `module_abi_version`, `types_abi_version` | `string` or `null` | `ABI_MISMATCH` |

This is the only list of bridge error codes:

| Code | Meaning |
| :--- | :--- |
| `MODULE_LOAD_FAILED` | The `.wasm` file could not be fetched, compiled or instantiated. |
| `ABI_MISMATCH` | Module and TypeScript types come from different builds. |
| `INSTANCE_DEAD` | This call or an earlier one trapped. Make a fresh instance. |
| `INSTANCE_FREED` | `free()` was called on the instance or on this transport handle, or a fresh instance retired the instance (§2.2.1). |
| `INVALID_REQUEST` | The input is malformed, has an unknown field, or breaks a rule of its type. |
| `SCENARIO_NOT_LOADED`, `MATCH_NOT_OPEN`, `REPLAY_NOT_OPEN` | The slot that the method needs is empty. |
| `SCENARIO_LOAD_FAILED` | `scenario_schema` or the scenario builder refused the archive. |
| `ASSET_NOT_FOUND` | The manifest has no such atlas. |
| `SIDE_NOT_LOCAL` | The side named, or the active side, is not played on this host. |
| `NOT_ACTIVE_TURN` | The side, power or turn of a planner request is not the active one. |
| `MATCH_ENDED` | The match has a victor and takes no more orders. |
| `REPLAY_NOT_FINISHED` | A replay was asked of a match that has not ended. |
| `SAVE_FORMAT_INVALID` | The file is neither save form, or its draft is damaged or belongs to another boundary. |
| `DRAFT_TOO_LARGE` | The open-turn draft is over the limit of §2.6.2, so no save was written. |
| `FOW_ERROR` | A view was refused; `fow_error_code` passes unchanged. |
| `MATCH_PROTOCOL_ERROR` | `match_protocol` refused; its code passes unchanged. |
| `STANDARD_AI_ERROR` | The AI failed and its turn could not be closed. |
| `ENGINE_ERROR` | The engine failed outside the cases above. |
| `INTERNAL_ERROR` | A result could not be written as JSON. |

Inside the envelope the upstream errors pass unchanged as an `EngineTransportError`, with its `validation_error` and `fow_error_code`. An `EngineTransportError` has no field for a match-protocol code; a refusal of `match_protocol` there is `ENGINE_ERROR`.

**Messages.** The reader of `message` is a developer of a client, in a console or a log. A message is fixed English text that says what was refused and what the caller does next. A client shows a person its own text, chosen by `code`. Three messages must say the next step: `INSTANCE_DEAD` (make a fresh instance and load the last save), a discarded turn (the open turn is gone; the match is at its last boundary) and a closed match (load the last save). No message repeats text from the input. A file name or field path in `scenario_error` is what `scenario_schema` already permits.

**Traps.** The raw module reports its own failures as values and never by throwing, so any exception that comes out of a call into the module is fatal. The wrapper marks the instance dead and throws an `InstanceDeadError` on that same call, with the original exception as its `cause`. Because that class is a `WebAssembly.RuntimeError`, the orchestrator starts its recovery on that call, whatever the original class was. The wrapper checks the JavaScript types of its arguments before it calls the module and refuses a wrong type with `INVALID_REQUEST` (`handleRequest` answers it inside the envelope), so that a caller's mistake never reaches the generated glue code and never kills an instance.

### 2.8 Who May See What

* A match has a list of local sides. Until the match has ended and is sealed (§2.3.2), every read that names a side is refused when that side is not local; afterwards the reads that §2.2 names for such a match are allowed for any side. Every change for the active side is refused when that side is not local. The one exception is `importTurnBundle`: it is the one way in which a turn of a side that is not local enters the match, and it applies recorded steps that `match_protocol` verifies.
* **What `local_sides` is.** It is a guard against a client asking for the wrong side by mistake, and the rule that keeps an e-mail opponent's view unreachable in normal use. It is no protection against the person who holds the page: that person can load a save with other local sides.
* Apart from the bytes of a save, nothing both-sided leaves the bridge before the match has ended and is sealed: no observer view, no observer render data, no replay, no records of a side that is not local. The observer rule is enforced upstream as well (RSK-082).
* **What the bridge cannot do.** In a single-player game the person's side and the AI's side are both local to one page. The bridge answers a read for either, and a report of the AI's turn holds what the AI's side sees and intends. Keeping both from the person is the client's duty. The bridge gives it the means: every read names one side, and no answer to such a read mixes two.
* **Saves.** A save holds the whole world and both sides' records, in the clear. It must stay with the host that made it until the match has ended; a client must offer turn bundles, and never saves, for play by e-mail. The bridge refuses to open a replay of an unfinished save, but a person with the file and other tools can read it.
* **Text from packs and models.** Text that comes from a pack or from a language model is data. A client shows it as plain text, never as markup: the scenario's `display_name`, `license` and `attribution`, the names of cities and zones, `prompt_key`, `label_key`, a dispatch's `summary_text`, memory banks, and the `national_intent`, `objectives_summary` and `constraints` texts of standing orders.

### 2.9 State, Build and Packaging

#### 2.9.1 State of an instance

| State | Entered by | What works |
| :--- | :--- | :--- |
| No scenario | `initWasm` | `loadScenario`, `inspectSave`, `init_match`, statistics |
| Scenario loaded | `loadScenario`; `closeMatch` or `shutdown` from "Match open", "Ended, not sealed" or "Match ended" | also scenario data, `startMatch`, `loadMatch`, `openReplayFromSave` |
| Match open | `startMatch`, `loadMatch`, `init_match` | also everything of §2.2.5 to §2.2.9, the staff record methods of §2.2.11 and the envelope |
| Ended, not sealed | a victor whose seal failed (§2.3.2) | reads of local sides; `saveMatch`, `exportTurnBundle` of the won turn and `openReplayFromMatch` try the seal first; no orders, no reads that cross sides |
| Match ended | a victor, once the last turn is sealed, or `loadMatch` of a finished match | reads, the observer, `saveMatch`, `exportTurnBundle` of any turn, `openReplayFromMatch`; no orders |
| Dead | any exception out of a call into the module (§2.7.2) | `free()` |
| Freed | `free()`, or retirement by a fresh instance | nothing; `free()` again is harmless |

In "No scenario", `closeMatch` and `shutdown` change nothing.

The replay slot is independent: it is empty or open in each state from "Scenario loaded" to "Match ended". A new live match or replay is built completely before it replaces the old one, whose memory is then used again (RSK-135). `loadScenario` empties both slots, because both belong to the scenario.

#### 2.9.2 Where an instance runs

An instance may live on the main thread, in a Web Worker or in Node. An AI turn, a save, a load and the opening of a replay are long calls that freeze the thread they run on, so a client must run the instance in a worker. The worker and its messages belong to `web_client`.

`createWasmEngineTransport` of `@open-hex/llm-orchestrator` calls `handleRequest` synchronously, so the orchestrator must run in the thread that holds the instance, that is in the worker.

#### 2.9.3 Build

Prerequisites: the Rust toolchain of `rust-toolchain.toml`, `wasm-pack` 0.15.2, `wasm-bindgen-cli` in the version of `Cargo.lock`, Node 22 and pnpm.

`packages/wasm-bridge/package.json` declares `@open-hex/protocol-types` as a workspace dependency, and `@open-hex/llm-orchestrator` as an optional peer dependency and also as a workspace development dependency, for types and tests.

The package declares the shapes of its transport module and of that module's handle itself, structurally equal to the orchestrator's `WasmBridgeModule` and `WasmBridgeInstance` (the object of `initWasm` has the members of that handle and the typed methods). The main entry therefore imports no type from the optional peer, and a consumer without the orchestrator type-checks; only `./fallback-policy` imports the orchestrator's types.

`pnpm --filter "@open-hex/wasm-bridge..." run build` is the one build command. It first builds the workspace packages that this package depends on, so a build from empty `dist/` folders of all packages must succeed (G-11). The build of this package runs `wasm-pack` twice and then the TypeScript compiler:

| Output under `packages/wasm-bridge/` | Made by | Committed |
| :--- | :--- | :-: |
| `package.json`, `tsconfig.json`, `src/`, `scripts/`, `tests/` | people | yes |
| `dist/web/` with `wasm_bridge_bg.wasm` | `wasm-pack`, target `web` | no |
| `dist/nodejs/` with `wasm_bridge_bg.wasm` | `wasm-pack`, target `nodejs` | no |
| `dist/*.js`, `dist/*.d.ts` | the TypeScript compiler, from the wrappers in `src/` | no |

| Export of the package | Condition | Entry |
| :--- | :--- | :--- |
| `.` | `types` | one declaration file for both |
| `.` | `node` | the Node wrapper, with `initWasm` and `createTransportModule` |
| `.` | `default` | the web wrapper, for pages and workers, with `initWasm` and `createTransportModule` |
| `./fallback-policy` | `types`, `default` | the policy of §2.5.3 |

* The two outputs are separate directories, and the wrapper entries are the only public way in (RSK-039).
* The web wrapper, its types and the policy import nothing from `node:`.
* `wasm-opt` is off, and the build fails when the installed `wasm-bindgen-cli` differs from `Cargo.lock`, so that nothing is downloaded (RSK-078).
* The build names the crate and never uses `--workspace`; `xtask` stays outside the default members (RSK-124). `cargo tree` for the `wasm32` build lists no code-generation crate.
* **For `web_client`:** it copies `dist/web/wasm_bridge_bg.wasm` into its own output and passes the address as `wasmLocation`, or keeps the file beside the glue code. The copy is that cut's work.

#### 2.9.4 After a trap

A trap loses everything in the dead instance, its match and boundary save included. The client makes a fresh instance with `initWasm`, calls `loadScenario` and then `loadMatch` with the last save it kept outside the instance. Everything since that save is lost. When the orchestrator's transport recovers, its `restoreSession` callback does this loading on the current instance, which it reaches with `initWasm()`. An instance object that the client held before that recovery is retired (§2.2.1), so the client asks `initWasm()` again.

### 2.10 System Invariants

| ID | Invariant |
| :--- | :--- |
| INV-1 | **Same result everywhere (CINV-1).** The same scenario, seed and steps give the same state hash through the bridge on `wasm32` as in native Rust. Imports and replays apply recorded steps and never call the AI or the executor. |
| INV-2 | **No leak between sides (CINV-2).** Until the match has ended and is sealed, no answer of a method for the match as it was started or loaded holds anything that a side which is not local in it sees, owns or plans, and no both-sided data at all. An answer for one side holds nothing that is hidden from that side. The bytes of a save are exempt: they hold both sides by design (§2.8). |
| INV-3 | **An illegal order changes nothing (CINV-4).** Every action, from a person, a planner or a draft, is validated before it is applied. A refused one leaves the state hash and the pending steps as they were. |
| INV-4 | **Packs are data (CINV-5).** Scenario bytes enter only through the loader of `scenario_schema`, by either method. No content of a pack is executed or changed, and images leave as the PNG bytes that were validated. |
| INV-5 | **Render data follows the viewport (CINV-8).** A render read builds and sends only chunks that meet the viewport. Without a change since the viewer's last read, it does no work over the whole map. |
| INV-6 | **No panic.** The crate denies `clippy::panic`, `clippy::unwrap_used`, `clippy::expect_used` and `clippy::indexing_slicing`. Any input to any method gives a typed result or a typed error (RSK-123). No message repeats input text. |
| INV-7 | **Copies only.** No value that a method returns changes when linear memory changes or is freed. |
| INV-8 | **Single slots.** There is one live instance per JavaScript context, and it holds at most one scenario, one live match and one replay. A retired, freed or dead instance holds no reference to its memory in the wrapper. |
| INV-9 | **One version.** No instance reaches a caller unless its `abiVersion()` equals the constant of `@open-hex/protocol-types`. |
| INV-10 | **Every turn is recorded.** Each step of a live match is in its session's log, and every closed turn has a key. No method reaches an engine past the session. |
| INV-11 | **No credential.** No method, option or DTO takes an API key, token or provider address, and no save, bundle or error holds one. |
| INV-12 | **Fail closed.** Any exception thrown out of the raw module marks the instance dead. No argument of a wrong JavaScript type reaches the module. |
| INV-13 | **No code generator in the module.** The `wasm32` build of the crate contains neither `schemars` nor `ts-rs`, and the generated types and `PROTOCOL_ABI_VERSION` are current. |

### 2.11 External Versions

Checked on 2027-01-01.

| Tool or crate | Used | Latest | Source |
| :--- | :--- | :--- | :--- |
| `wasm-bindgen`, `wasm-bindgen-cli` | 0.2.130, pinned in `Cargo.lock` | 0.2.132 (2026-12-31) | https://crates.io/api/v1/crates/wasm-bindgen , https://crates.io/api/v1/crates/wasm-bindgen-cli , https://raw.githubusercontent.com/wasm-bindgen/wasm-bindgen/main/CHANGELOG.md |
| `wasm-pack` | 0.15.2 | 0.15.2 (2026-12-16) | https://crates.io/api/v1/crates/wasm-pack , https://wasm-bindgen.github.io/wasm-pack/ |
| Node 22, end of life | April 2027 | date not fetched anew for this design | https://nodejs.org/en/about/previous-releases |
| Browser of the trial | Chrome 156 in the desktop app's browser pane | | seen in the pane |

The other versions are the repository's pins in `Cargo.toml`, `rust-toolchain.toml` and `package.json`, and were not compared with newer releases; `js-sys`, which this cut adds to `Cargo.toml`, takes the version that goes with `wasm-bindgen` 0.2.130.

Assumptions about `wasm-pack` that no document confirmed; each is an early trial of the build:

* `UNVERIFIED_LIVE_ASSUMPTION`: `wasm-pack` uses an installed `wasm-bindgen-cli` of the right version and downloads none.
* `UNVERIFIED_LIVE_ASSUMPTION`: the key `wasm-opt = false` under `[package.metadata.wasm-pack.profile.release]` turns the optimizer off.

If either is false, the build script calls `cargo build` and the installed `wasm-bindgen` itself. The outputs and exports of §2.9.3 stay the same.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/wasm_bridge` and `packages/wasm-bridge` as in Section 2.
* The registration of this cut's root DTOs in `crates/xtask`, the files it generates, and the pinned digest of §2.1.
* A Node script that plays the story of G-1 on the real pack.
* The trial page for the browser trial of §4.3.3.
* `docs/openspec/specs/wasm_bridge/handoff_notes.md` with the measured figures and the duties of the client. This is the complete list of those duties:
  * run the instance in a worker (§2.9.2);
  * run the orchestrator in the thread that holds the instance (§2.9.2);
  * give an orchestrator that shares the instance `createTransportModule()`, and call `free()` only on an instance the client made (§2.2.1);
  * show text from packs and language models as plain text (§2.8);
  * show a person the client's own text for an error, chosen by `code` (§2.7.2);
  * keep the AI side's view and report from the person (§2.8);
  * keep saves private, and offer turn bundles, never saves, for play by e-mail (§2.8);
  * call `prepareSave` at the start of a person's turn (§2.6.1);
  * keep a save outside the instance, at least at the start of every person's turn (§2.6.1, §2.9.4);
  * after a trap, restore from that save, in `restoreSession` when the orchestrator's transport recovers, and then ask `initWasm()` for the instance again (§2.9.4);
  * after any envelope error, call `getMatchStatus()`, and load the last save when the match was closed (§2.3.4);
  * stop retrying a turn that is discarded a second time, or that fails to close again after a restore, and offer an earlier save (§2.3.4);
  * after `playStandardAiTurn` discarded the turn or closed the match, pass that turn with `end_turn` and do not call it again (§2.5.1);
  * pass a High Command's standing orders again in each turn to keep them in force (§2.5.1);
  * on `DRAFT_TOO_LARGE`, end the turn and save at the boundary (§2.6.2);
  * drop the render cache with the instance (§2.4.1);
  * pan and redraw from the render cache while nothing has changed (§2.4.2);
  * restore from bridge saves only (§2.5.2);
  * copy the `.wasm` file into the client's own output, or keep it beside the glue code (§2.9.3).

  The notes also record the two effects of the version change (§2.1): CLI sessions saved before it are refused, and the stdio host must be rebuilt. The file also tells Machine 1 about the point below and passes on the request of §3.3 for a function in `match_protocol`.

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
| Moving the stdio host to `turn_engine` | The host belongs to `tactical_executor`, a finished crate of an earlier cut that this cut may not edit. §3.1 states the difference that stays. |
| A function in `match_protocol` that returns the last boundary's container | It would make the boundary save of §2.6.1 unnecessary. The deciding reason: `match_protocol` is a finished crate owned by Machine 1, which this cut is not permitted to edit. The hand-off notes pass the request on. When the function exists, an amendment removes the boundary save, `prepareSave`, `boundary_save_ready` and `boundary_save_bytes`. It is the first remedy to ask for if G-6 or the first order of a turn is too slow. |
| An alternative key on conflict, or a check of foreign keys at load and import | No host but the bridge closes turns of `match_protocol` (§2.3.3). Revisit when another one does. |
| Replay of an unfinished match for local sides only | `match_protocol` forbids it during a live match, and the bridge cannot tell whether a save's match is still being played elsewhere. |
| Moving the workspace to the next long-term-support line of Node | It is a change for all packages and not this cut's. Node 22 reaches its end of life in April 2027 (§2.11). |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
|---|---|---|
| [ ] | `crates/wasm_bridge` | unit, probe |
| [ ] | `crates/wasm_bridge/Cargo.toml` and root `Cargo.toml` lines | linter |
| [ ] | `initWasm`, web wrapper | probe |
| [ ] | `initWasm`, Node wrapper | unit |
| [ ] | `createTransportModule` | unit |
| [ ] | `@open-hex/wasm-bridge/fallback-policy` | unit |
| [ ] | `packages/wasm-bridge/package.json` | unit |
| [ ] | `packages/wasm-bridge` build script | unit, probe |
| [ ] | Node script for the story of G-1 | probe |
| [ ] | Browser trial page | probe |
| [ ] | Registration of this cut's root DTOs in `crates/xtask` | unit, linter |
| [ ] | Error classes `WasmBridgeError` and `InstanceDeadError` | unit |
| [ ] | Generated types of the root DTOs of §2.7.1 | unit, linter |
| [ ] | `docs/openspec/specs/wasm_bridge/handoff_notes.md` | probe |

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
| INV-6 | unit | Deterministic Assertion: hostile input to every method gives a typed error and no message repeats input text |
| INV-7 | unit | Deterministic Assertion |
| INV-8 | unit | Deterministic Assertion |
| INV-9 | unit | Deterministic Assertion |
| INV-10 | unit | Deterministic Assertion |
| INV-11 | unit | Deterministic Assertion |
| INV-12 | unit | Deterministic Assertion |
| INV-13 | linter | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

Run from the repository root, in this order. No step uses the network.

| Command | What it covers |
| :--- | :--- |
| `cargo fmt --all -- --check` | Format |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lints, native (supporting check of INV-6) |
| `cargo clippy -p wasm_bridge --target wasm32-unknown-unknown --all-targets -- -D warnings` | Lints, `wasm32` (supporting check of INV-6) |
| `cargo test -p wasm_bridge --no-fail-fast` | The dispatch core, native: every rule of §2.3 to §2.8 on small scenarios; hostile input to every method, which must give a typed error whose message repeats none of it (INV-6); and the three-round game (G-9). Among the checks: a table of every envelope request while the active side is not local; a garrison victory followed by `execute_theater_plan`, answered with `MATCH_ENDED`; and a conformance check that runs one script of envelope requests natively through the bridge and through the shared `EngineTransportHost` over the same engine state and requires equal answers, apart from the stated bridge rules (§2.3.1) |
| `cargo test -p wasm_bridge --target wasm32-unknown-unknown` | The real exports under Node, and the three-round hash on `wasm32` (INV-1, INV-7) |
| `cargo test --workspace --no-fail-fast` | The rest of the workspace |
| `cargo run -p xtask -- check` | Generated types and `PROTOCOL_ABI_VERSION` are current (INV-13) |
| `cargo tree -p wasm_bridge --target wasm32-unknown-unknown -e normal` | No `schemars` or `ts-rs` in the `.wasm` (INV-13) |
| `pnpm -r run build` | All packages, this one included |
| `pnpm --filter @open-hex/wasm-bridge run test` | `node --test` on `dist/nodejs`: wrapper, version check, trap and fresh instance, an exception of any class out of the raw module and arguments of wrong types (INV-12), policy, and the orchestrator's transport over the package (G-10) |
| `pnpm -r run test` and `pnpm --filter @open-hex/llm-orchestrator run lint` | The other packages with the new version constant |

The check of G-10 gives the orchestrator `createTransportModule()` through its option `wasmModule`. The trap is simulated at the wrapper's boundary to the raw module, by a `WebAssembly.RuntimeError` thrown in the middle of a match after several orders. The transport then makes a real fresh instance, its `restoreSession` callback reaches it with `initWasm()` and loads the scenario and the save kept before, and the state hash after recovery equals the hash at that save. A real trap is produced only in the first trial of §4.3.4. The same tests make one model call fail and check that the orchestrator receives the Standard AI's orders through the ready policy, and compare the staff's dispatches and memory banks before `saveMatch` and after `loadMatch` (G-10).

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The story of G-1 in Node | The script loads the real pack, starts a match, makes a legal and an illegal order, lets the AI play, saves and loads inside a turn with equal hashes, then plays a whole AI game to its victor and steps through its replay. Times and sizes of G-2 to G-8 are printed, as a cross-check of the browser figures. It also runs the ten cycles of G-8 in a fresh instance and prints linear memory after cycles 3 and 10, and runs the twenty instance cycles of G-8, with garbage collection forced between cycles, and prints the resident memory after cycles 5 and 20. The save of the finished game is kept for the browser trial. | Agent, command line | Release build; files in a scratch directory. |
| The same in a browser, once in a page and once in a worker | `initWasm`; scenario load; match start; a `FowView` and render data read, and a second render read that receives no unchanged chunk; a human order; an AI power turn; a save with an open-turn draft and its load; one replay step from the finished save; `free()` and then a fresh instance that works. Zero console errors and page errors. The worker also plays one whole AI game (G-5), calls `prepareSave`, `saveMatch` and `loadMatch` at its start and at its end (G-6), opens and steps that game's replay (G-7), and runs the ten cycles of G-8 in a fresh instance, not in the one that played the whole game. G-2 to G-8 are judged by the figures from the browser worker; the second measure of G-8 (memory across instances) is judged in Node. | Agent, the desktop app's browser pane | See the boundary below. |
| The package builds offline (G-11) | The build command of §2.9.3 succeeds from empty `dist/` directories of all packages with networking disabled for the process. | Agent, command line | The tools of §2.9.3 installed beforehand. |
| The hand-off notes are complete | A manual check that the notes carry everything §3.1 requires of them: every client duty, the figures the build measured, the two effects of the version change, and what the file tells Machine 1 (the stdio host difference that stays and the request of §3.3). | Agent, reading the file | After the Node script and the browser trial. |

**Safety boundary of the browser trial.** The server listens on 127.0.0.1 only and serves a scratch copy of the trial page, the package output, the pack archive and the finished save. The page makes no request to another host, and the network list of the pane is read to confirm it. No account, credential or personal file is used. The trial runs in a tab of its own in the browser pane and uses neither the desktop's mouse and keyboard nor another browser. Afterward the tab is closed, the server is stopped by the process identifier it was started with, and the scratch directory is deleted.

#### 4.3.4 What the Build Tries First

Each answer can change this design, so it comes before the rest of the build:

1. **A fresh instance.** The glue code for the web returns early once it is initialized, and the code for Node makes its instance at import. Find how the wrapper makes a second instance with new linear memory on both, also after a trap, and how much resident memory repeated instances keep (G-8). The trap here is a real one, from a scratch build with a deliberately trapping export that is not part of the package. What stays fixed is the contract of §2.2.1: a fresh instance has new linear memory and works after a trap. Only the mechanism is open. If a target has no such mechanism, this design is amended before the rest is built.
2. **Save and load on `wasm32`.** Time and peak memory for the 54 MB body of a whole game, in Node and in the browser (G-6, G-8).
3. **Render data.** JSON size and time for the whole map and for a screen-sized viewport (G-3).
4. **`wasm-pack` without downloads.** The two assumptions of §2.11, with networking disabled.
5. **The shared envelope host.** Whether `EngineTransportHost` builds over the session's recording engine (§2.3.1). When it does not, the bridge serves those requests itself.
