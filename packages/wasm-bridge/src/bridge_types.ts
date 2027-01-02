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
   * made from then on.
   */
  readonly wasmLocation?: string | URL;
}

/**
 * Borrowed access of the orchestrator to one instance (design §2.2.1). It has the shape of the
 * orchestrator's type `WasmBridgeInstance`.
 */
export interface TransportHandle {
  /** Returns the `PROTOCOL_ABI_VERSION` compiled into the module. */
  abiVersion(): string;
  /** Answers one envelope request, given and returned as JSON text (design §2.3). */
  handleRequest(requestJson: string): string;
  /** Detaches this handle; the instance and its match stay alive. */
  free(): void;
}

/**
 * One WebAssembly instance with its scenario, its live match and its replay (design §2.2). Every
 * method runs to its end before it returns. A method other than `handleRequest` and `free` throws
 * a `WasmBridgeError` when the module refuses the call; every method but `free` throws an
 * `InstanceDeadError` on a dead instance and `INSTANCE_FREED` on a freed or retired one.
 */
export interface WasmBridgeInstance extends TransportHandle {
  /** 1 for the first instance of a JavaScript context and one more for each made after it. */
  readonly generation: number;
  /** Gives up all slots and the linear memory. A second call does nothing. */
  free(): void;
  /** Returns the size of the linear memory. */
  getMemoryStatistics(): MemoryStatisticsDto;

  /** Loads a `.openhex` archive into the scenario slot and empties the match and the replay. */
  loadScenario(archive: Uint8Array): ScenarioSummaryDto;
  /** Returns the summary of the loaded scenario. */
  getScenarioSummary(): ScenarioSummaryDto;
  /** Returns the reference data of the loaded scenario. */
  getScenarioReference(): ScenarioReferenceDto;
  /** Returns the asset manifest of the loaded scenario. */
  getAssetManifest(): AssetManifest;
  /** Returns the PNG bytes of one atlas of the manifest. */
  getAssetPng(atlasId: string): Uint8Array;

  /** Starts a match on the loaded scenario and replaces the live match. */
  startMatch(request: StartMatchRequestDto): MatchStatusDto;
  /** Returns the status of the live match. */
  getMatchStatus(): MatchStatusDto;
  /** Empties the match slot. */
  closeMatch(): void;

  /** Returns the render data of one viewer, with the chunks that the caller lacks. */
  getRenderData(request: RenderDataRequestDto): RenderDataDto;
  /** Returns the view without fog of a match that has ended, live or in the replay. */
  getObserverView(source: ViewSourceDto): ObserverView;
  /** Returns one side's view at the replay's position. */
  getReplayFowView(sideId: string): FowView;

  /** Lets the Standard AI play the whole turn of the active power and closes it. */
  playStandardAiTurn(request: StandardAiTurnRequestDto): StandardAiTurnDto;
  /** Plans the strategic stage of the active power; it changes nothing. */
  planStrategicFallback(request: StrategicFallbackRequestDto): StrategicFallbackDto;
  /** Plans one theater of the active power and applies its garrison orders. */
  planTheaterFallback(request: TheaterFallbackRequestDto): TheaterFallbackDto;

  /** Returns the save file of the live match. */
  saveMatch(): Uint8Array;
  /** Reads the header of a save file without loading it. */
  inspectSave(save: Uint8Array): SaveSummaryDto;
  /** Loads a save file into the match slot. */
  loadMatch(save: Uint8Array, request: LoadMatchRequestDto): LoadMatchReportDto;

  /** Returns the bundle of one closed turn as opaque JSON text. */
  exportTurnBundle(turnSeq: number): string;
  /** Applies the turn bundle of a side that is played on another host. */
  importTurnBundle(bundleJson: string): ImportTurnBundleReportDto;

  /** Opens the replay of the live match, which must have ended. */
  openReplayFromMatch(): ReplayStatusDto;
  /** Opens the replay of a save file of a match that has ended. */
  openReplayFromSave(save: Uint8Array): ReplayStatusDto;
  /** Moves the replay to a turn, or one step forward or backward. */
  moveReplay(move: ReplayMoveDto): ReplayStatusDto;
  /** Returns the position of the replay. */
  getReplayStatus(): ReplayStatusDto;
  /** Empties the replay slot. */
  closeReplay(): void;

  /** Stores one dispatch of a language-model staff in the match. */
  recordStaffDispatch(request: StaffDispatchRequestDto): void;
  /** Stores one memory bank of a side's staff in the match. */
  setMemoryEnvelope(sideId: string, memoryEnvelope: MemoryEnvelope): void;
  /** Returns the dispatches and memory banks of one side. */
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
