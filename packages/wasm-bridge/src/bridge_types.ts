/** Public types of the package: the options, an instance and the transport module (design §2.2). */

import type {
  AssetManifest,
  FowView,
  ImportTurnBundleReportDto,
  LoadMatchReportDto,
  LoadMatchRequestDto,
  MatchStatusDto,
  MemoryEnvelope,
  MemoryStatisticsDto,
  ObserverView,
  RenderDataDto,
  RenderDataRequestDto,
  ReplayMoveDto,
  ReplayStatusDto,
  SaveSummaryDto,
  ScenarioReferenceDto,
  ScenarioSummaryDto,
  StaffDispatchRequestDto,
  StaffRecordsDto,
  StaffRecordsRequestDto,
  StandardAiTurnDto,
  StandardAiTurnRequestDto,
  StartMatchRequestDto,
  StrategicFallbackDto,
  StrategicFallbackRequestDto,
  TheaterFallbackDto,
  TheaterFallbackRequestDto,
  ViewSourceDto
} from "@open-hex/protocol-types";

/** Options of `initWasm` (design §2.2.1). */
export interface InitWasmOptions {
  /** `true`: make a new instance with new linear memory and retire the former one. */
  readonly forceFreshInstance?: boolean;
  /**
   * Where the `.wasm` file is, as a URL or, in Node, a file path. It applies to every instance
   * made from then on. A location from which no instance could be made does not stay: a later
   * call that names no location uses the one before it.
   */
  readonly wasmLocation?: string | URL;
}

/**
 * Borrowed access of the orchestrator to one instance (design §2.2.1). It has the shape of the
 * orchestrator's type `WasmBridgeInstance`.
 *
 * `abiVersion` and `handleRequest` throw an `InstanceDeadError` once the instance is dead or a
 * fresh instance has replaced it, also when it was replaced while it was live, so that the
 * orchestrator starts its recovery. They throw a `WasmBridgeError` with `INSTANCE_FREED` when
 * this handle itself was freed, and while the instance is freed and not yet replaced.
 */
export interface TransportHandle {
  /** Returns the `PROTOCOL_ABI_VERSION` compiled into the module. */
  abiVersion(): string;
  /**
   * Answers one envelope request, given and returned as JSON text (design §2.3). A request that
   * the engine refuses is answered with an error inside the envelope and is not thrown.
   */
  handleRequest(requestJson: string): string;
  /** Detaches this handle; the instance and its match stay alive. A second call does nothing. */
  free(): void;
}

/**
 * One WebAssembly instance with its scenario, its live match and its replay (design §2.2). Every
 * method runs to its end before it returns. A method other than `handleRequest` and `free` throws
 * a `WasmBridgeError` when the module refuses the call; every method but `free` throws an
 * `InstanceDeadError` on a dead instance, also once a fresh instance has retired it, and
 * `INSTANCE_FREED` on a freed instance and on one that was retired while it was live. The
 * codes named at a method are the `code` of that `WasmBridgeError`; a refused call changes
 * nothing unless the method says so.
 */
export interface WasmBridgeInstance extends TransportHandle {
  /** 1 for the first instance of a JavaScript context and one more for each made after it. */
  readonly generation: number;
  /** Gives up all slots and the linear memory. A second call does nothing. */
  free(): void;
  /** Returns the size of the linear memory. */
  getMemoryStatistics(): MemoryStatisticsDto;

  /**
   * Loads a `.openhex` archive into the scenario slot and empties the match and the replay.
   * Throws `SCENARIO_LOAD_FAILED` for an archive that is refused; the slots then stay as they were.
   */
  loadScenario(archive: Uint8Array): ScenarioSummaryDto;
  /** Returns the summary of the loaded scenario. Throws `SCENARIO_NOT_LOADED`. */
  getScenarioSummary(): ScenarioSummaryDto;
  /** Returns the reference data of the loaded scenario. Throws `SCENARIO_NOT_LOADED`. */
  getScenarioReference(): ScenarioReferenceDto;
  /**
   * Returns the asset manifest of the loaded scenario, or `null` for a pack without art
   * (design §2.2.4). Throws `SCENARIO_NOT_LOADED`.
   */
  getAssetManifest(): AssetManifest | null;
  /**
   * Returns the PNG bytes of one atlas of the manifest. Throws `SCENARIO_NOT_LOADED`, and
   * `ASSET_NOT_FOUND` when the manifest has no atlas of that name.
   */
  getAssetPng(atlasId: string): Uint8Array;

  /**
   * Starts a match on the loaded scenario and replaces the live match. Throws `INVALID_REQUEST`
   * for local sides that are empty, repeated or not playable, and for a missing or default-form
   * match identifier when not every playable side is local; `SCENARIO_NOT_LOADED`;
   * `MATCH_PROTOCOL_ERROR` when the session cannot be made.
   */
  startMatch(request: StartMatchRequestDto): MatchStatusDto;
  /** Returns the status of the live match. Throws `MATCH_NOT_OPEN`. */
  getMatchStatus(): MatchStatusDto;
  /** Empties the match slot; closing an empty slot succeeds. */
  closeMatch(): void;

  /**
   * Returns the render data of one viewer, with the chunks that the caller lacks. Throws
   * `INVALID_REQUEST` for a chunk held twice; `MATCH_NOT_OPEN` or `REPLAY_NOT_OPEN`;
   * `SIDE_NOT_LOCAL` for a side of the live match that is not local while the match is not
   * sealed; `FOW_ERROR` when the view is refused.
   */
  getRenderData(request: RenderDataRequestDto): RenderDataDto;
  /**
   * Returns the view without fog of a match that has ended, live or in the replay. Throws
   * `MATCH_NOT_OPEN` or `REPLAY_NOT_OPEN`, and `FOW_ERROR` with `OBSERVER_NOT_ALLOWED` for a
   * live match that has not ended or is not sealed.
   */
  getObserverView(source: ViewSourceDto): ObserverView;
  /**
   * Returns one side's view at the replay's position. Throws `INVALID_REQUEST` for a malformed
   * side identifier, `REPLAY_NOT_OPEN`, and `FOW_ERROR` when the view is refused.
   */
  getReplayFowView(sideId: string): FowView;

  /**
   * Lets the Standard AI play the whole turn of the active power and closes it. An AI that fails
   * inside the turn is reported in the result's `ai_error`, with the turn closed. Throws
   * `MATCH_NOT_OPEN`; `MATCH_ENDED` on a match that has a victor; `SIDE_NOT_LOCAL`;
   * `STANDARD_AI_ERROR` or `MATCH_PROTOCOL_ERROR` when the turn could not be closed. These last
   * two carry `turn_discarded` (the open turn is gone, the match is at its last clean boundary)
   * or `match_closed` (the match slot is empty).
   */
  playStandardAiTurn(request: StandardAiTurnRequestDto): StandardAiTurnDto;
  /**
   * Plans the strategic stage of the active power; it changes nothing. During the strategic
   * stage the result holds actions and standing orders, afterward standing orders only. A
   * planner that fails is reported in `planner_error` and is not thrown. Throws `MATCH_NOT_OPEN`;
   * `SIDE_NOT_LOCAL`; `MATCH_ENDED`; `NOT_ACTIVE_TURN` when side, power or round is not the
   * active one; `FOW_ERROR` when the view is refused.
   */
  planStrategicFallback(request: StrategicFallbackRequestDto): StrategicFallbackDto;
  /**
   * Plans one theater of the active power and applies its garrison orders to the match. The
   * first call of a power turn makes the plan that every theater of the turn uses; a repeated
   * call for a theater returns the kept result and applies nothing again. Throws
   * `INVALID_REQUEST` for a command that is no theater of the active power; `MATCH_NOT_OPEN`;
   * `SIDE_NOT_LOCAL`; `MATCH_ENDED`; `NOT_ACTIVE_TURN`; `FOW_ERROR` with `STAGE_VIOLATION`
   * during the strategic stage; `ENGINE_ERROR` with `turn_discarded` or `match_closed` when a
   * garrison order broke the engine.
   */
  planTheaterFallback(request: TheaterFallbackRequestDto): TheaterFallbackDto;

  /**
   * Returns the save file of the live match; it first seals the last turn of a won match.
   * Throws `MATCH_NOT_OPEN`; `SAVE_TOO_LARGE` when the file would be over 16 MiB, with no save
   * written; `MATCH_PROTOCOL_ERROR` when the seal or the writing fails.
   */
  saveMatch(): Uint8Array;
  /**
   * Reads the header of a save file without loading it. Throws `SAVE_TOO_LARGE`,
   * `SAVE_FORMAT_INVALID`, and `MATCH_PROTOCOL_ERROR` when the header is refused.
   */
  inspectSave(save: Uint8Array): SaveSummaryDto;
  /**
   * Loads a save file into the match slot and replays the orders of its open turn; the report
   * counts the steps and records that no longer applied and were dropped. Throws
   * `INVALID_REQUEST` for local sides that break the rule of `startMatch`, and for a save whose
   * match identifier has the default form when not every playable side is local;
   * `SCENARIO_NOT_LOADED`;
   * `SAVE_TOO_LARGE`; `SAVE_FORMAT_INVALID` for a damaged file or draft (load again with
   * `discard_draft` to start at the clean boundary); `SIDE_NOT_LOCAL` for a draft of a side that
   * is not local; `MATCH_PROTOCOL_ERROR` when the container is refused.
   */
  loadMatch(save: Uint8Array, request: LoadMatchRequestDto): LoadMatchReportDto;

  /**
   * Returns the bundle of one closed turn as opaque JSON text; it first seals the last turn of
   * a won match. Throws `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL` for a turn of a side that is not
   * local while the match is not sealed; `MATCH_PROTOCOL_ERROR` when the turn is not closed.
   */
  exportTurnBundle(turnSeq: number): string;
  /**
   * Applies the turn bundle of a side that is played on another host; the match must be at a
   * clean boundary. The report says whether the bundle was applied now or had been applied
   * before. Throws `MATCH_NOT_OPEN`; `INVALID_REQUEST` for a turn of a local side;
   * `MATCH_PROTOCOL_ERROR` when the text is no bundle or is refused, with the match unchanged.
   */
  importTurnBundle(bundleJson: string): ImportTurnBundleReportDto;

  /**
   * Opens the replay of the live match, which must have ended; it first seals the last turn.
   * Throws `MATCH_NOT_OPEN`; `REPLAY_NOT_FINISHED` while the match has no victor;
   * `MATCH_PROTOCOL_ERROR` when the seal fails or the replay cannot be built.
   */
  openReplayFromMatch(): ReplayStatusDto;
  /**
   * Opens the replay of a save file of a match that has ended. Throws `SCENARIO_NOT_LOADED`;
   * `SAVE_TOO_LARGE`; `SAVE_FORMAT_INVALID`; `REPLAY_NOT_FINISHED` for a save without a victor;
   * `MATCH_PROTOCOL_ERROR` when the container is refused.
   */
  openReplayFromSave(save: Uint8Array): ReplayStatusDto;
  /**
   * Moves the replay to a turn, or one step forward or backward. Throws `REPLAY_NOT_OPEN`, and
   * `MATCH_PROTOCOL_ERROR` with `REPLAY_TURN_OUT_OF_RANGE` for a turn the match does not have.
   */
  moveReplay(move: ReplayMoveDto): ReplayStatusDto;
  /** Returns the position of the replay. Throws `REPLAY_NOT_OPEN`. */
  getReplayStatus(): ReplayStatusDto;
  /** Empties the replay slot; closing an empty slot succeeds. */
  closeReplay(): void;

  /**
   * Stores one dispatch of a language-model staff in the match. A summary over 2,048 bytes is
   * cut to that length at a character boundary. Throws `INVALID_REQUEST` for a power that has
   * had no turn; `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL`; `MATCH_PROTOCOL_ERROR` when the dispatch is
   * refused, with `CREDENTIAL_REJECTED` for a credential anywhere in the summary.
   */
  recordStaffDispatch(request: StaffDispatchRequestDto): void;
  /**
   * Stores one memory bank of a side's staff in the match, in place of the older bank of its
   * kind. Throws `INVALID_REQUEST` for a malformed side identifier or bank and for a bank over
   * 16 MiB; `MATCH_NOT_OPEN`; `SIDE_NOT_LOCAL`; `MATCH_PROTOCOL_ERROR` when the bank is refused.
   */
  setMemoryEnvelope(sideId: string, memoryEnvelope: MemoryEnvelope): void;
  /**
   * Returns the dispatches and memory banks of one side. Throws `MATCH_NOT_OPEN` or
   * `REPLAY_NOT_OPEN`; `SIDE_NOT_LOCAL` for a side of the live match that is not local while
   * the match is not sealed; `MATCH_PROTOCOL_ERROR` when the read of a memory bank is refused.
   */
  getStaffRecords(request: StaffRecordsRequestDto): StaffRecordsDto;
}

/**
 * Module object for the orchestrator's option `wasmModule` (design §2.2.1). It has the shape of
 * the orchestrator's type `WasmBridgeModule`.
 */
export interface TransportModule {
  /**
   * Resolves to a new borrowed handle on the current instance of the JavaScript context, making
   * an instance when there is none. `forceFreshInstance` never retires a live instance here.
   */
  initWasm(options?: InitWasmOptions): Promise<TransportHandle>;
}
