/** The object that `initWasm` hands out: the typed methods of one instance (design §2.2). */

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
import { checkedBytes, checkedJson, checkedText, checkedTurnNumber } from "./argument_checks.js";
import type { WasmBridgeInstance } from "./bridge_types.js";
import { answerEnvelope } from "./envelope_call.js";
import type { ModuleLink, RawResult } from "./module_link.js";
import type { RawArgument, RawMethodName } from "./raw_module.js";
import { bytesOf, nothingOf, textOf, valueOf } from "./raw_results.js";

/**
 * One instance as its owner sees it. Every method follows the rules of design §2.2.2; the
 * interface `WasmBridgeInstance` says what each one does.
 */
class BridgeInstance implements WasmBridgeInstance {
  /** @inheritDoc */
  readonly generation: number;
  /** The link to the raw module of this instance. */
  readonly #link: ModuleLink;

  /**
   * @param link - The link to the raw module of this instance.
   * @param generation - The number of this instance within its JavaScript context.
   */
  constructor(link: ModuleLink, generation: number) {
    this.#link = link;
    this.generation = generation;
  }

  /**
   * Calls one raw method. The life of the instance is checked before the arguments, so that a
   * dead or freed instance answers every call in the same way.
   */
  #call(rawName: RawMethodName, checkArguments: () => RawArgument[] = () => []): RawResult {
    this.#link.assertLive();
    return this.#link.call(rawName, checkArguments());
  }

  /** @inheritDoc */
  abiVersion(): string {
    return textOf(this.#call("abi_version"));
  }

  /** @inheritDoc */
  handleRequest(requestJson: string): string {
    this.#link.assertLive();
    return answerEnvelope(this.#link, "handle_request", requestJson);
  }

  /** @inheritDoc */
  free(): void {
    this.#link.free();
  }

  /** @inheritDoc */
  getMemoryStatistics(): MemoryStatisticsDto {
    return valueOf(this.#call("get_memory_statistics"));
  }

  /** @inheritDoc */
  loadScenario(archive: Uint8Array): ScenarioSummaryDto {
    return valueOf(this.#call("load_scenario", () => [checkedBytes(archive, "archive")]));
  }

  /** @inheritDoc */
  getScenarioSummary(): ScenarioSummaryDto {
    return valueOf(this.#call("get_scenario_summary"));
  }

  /** @inheritDoc */
  getScenarioReference(): ScenarioReferenceDto {
    return valueOf(this.#call("get_scenario_reference"));
  }

  /** @inheritDoc */
  getAssetManifest(): AssetManifest | null {
    return valueOf(this.#call("get_asset_manifest"));
  }

  /** @inheritDoc */
  getAssetPng(atlasId: string): Uint8Array {
    return bytesOf(this.#call("get_asset_png", () => [checkedText(atlasId, "atlasId")]));
  }

  /** @inheritDoc */
  startMatch(request: StartMatchRequestDto): MatchStatusDto {
    return valueOf(this.#call("start_match", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  getMatchStatus(): MatchStatusDto {
    return valueOf(this.#call("get_match_status"));
  }

  /** @inheritDoc */
  closeMatch(): void {
    nothingOf(this.#call("close_match"));
  }

  /** @inheritDoc */
  getRenderData(request: RenderDataRequestDto): RenderDataDto {
    return valueOf(this.#call("get_render_data", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  getObserverView(source: ViewSourceDto): ObserverView {
    return valueOf(this.#call("get_observer_view", () => [checkedText(source, "source")]));
  }

  /** @inheritDoc */
  getReplayFowView(sideId: string): FowView {
    return valueOf(this.#call("get_replay_fow_view", () => [checkedText(sideId, "sideId")]));
  }

  /** @inheritDoc */
  playStandardAiTurn(request: StandardAiTurnRequestDto): StandardAiTurnDto {
    return valueOf(this.#call("play_standard_ai_turn", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  planStrategicFallback(request: StrategicFallbackRequestDto): StrategicFallbackDto {
    return valueOf(this.#call("plan_strategic_fallback", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  planTheaterFallback(request: TheaterFallbackRequestDto): TheaterFallbackDto {
    return valueOf(this.#call("plan_theater_fallback", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  saveMatch(): Uint8Array {
    return bytesOf(this.#call("save_match"));
  }

  /** @inheritDoc */
  inspectSave(save: Uint8Array): SaveSummaryDto {
    return valueOf(this.#call("inspect_save", () => [checkedBytes(save, "save")]));
  }

  /** @inheritDoc */
  loadMatch(save: Uint8Array, request: LoadMatchRequestDto): LoadMatchReportDto {
    return valueOf(
      this.#call("load_match", () => [checkedBytes(save, "save"), checkedJson(request, "request")])
    );
  }

  /** @inheritDoc */
  exportTurnBundle(turnSeq: number): string {
    return textOf(this.#call("export_turn_bundle", () => [checkedTurnNumber(turnSeq, "turnSeq")]));
  }

  /** @inheritDoc */
  importTurnBundle(bundleJson: string): ImportTurnBundleReportDto {
    return valueOf(
      this.#call("import_turn_bundle", () => [checkedText(bundleJson, "bundleJson")])
    );
  }

  /** @inheritDoc */
  openReplayFromMatch(): ReplayStatusDto {
    return valueOf(this.#call("open_replay_from_match"));
  }

  /** @inheritDoc */
  openReplayFromSave(save: Uint8Array): ReplayStatusDto {
    return valueOf(this.#call("open_replay_from_save", () => [checkedBytes(save, "save")]));
  }

  /** @inheritDoc */
  moveReplay(move: ReplayMoveDto): ReplayStatusDto {
    return valueOf(this.#call("move_replay", () => [checkedJson(move, "move")]));
  }

  /** @inheritDoc */
  getReplayStatus(): ReplayStatusDto {
    return valueOf(this.#call("get_replay_status"));
  }

  /** @inheritDoc */
  closeReplay(): void {
    nothingOf(this.#call("close_replay"));
  }

  /** @inheritDoc */
  recordStaffDispatch(request: StaffDispatchRequestDto): void {
    nothingOf(this.#call("record_staff_dispatch", () => [checkedJson(request, "request")]));
  }

  /** @inheritDoc */
  setMemoryEnvelope(sideId: string, memoryEnvelope: MemoryEnvelope): void {
    nothingOf(
      this.#call("set_memory_envelope", () => [
        checkedText(sideId, "sideId"),
        checkedJson(memoryEnvelope, "memoryEnvelope")
      ])
    );
  }

  /** @inheritDoc */
  getStaffRecords(request: StaffRecordsRequestDto): StaffRecordsDto {
    return valueOf(this.#call("get_staff_records", () => [checkedJson(request, "request")]));
  }
}

/**
 * Creates the object of one instance for its owner.
 *
 * @param link - The link to the raw module of the instance.
 * @param generation - The number of the instance within its JavaScript context.
 * @returns The instance; each of its methods is documented on `WasmBridgeInstance`.
 */
export function createInstance(link: ModuleLink, generation: number): WasmBridgeInstance {
  return new BridgeInstance(link, generation);
}
