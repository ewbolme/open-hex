/**
 * The raw module: the exports of one WebAssembly instance as a loader hands them to the wrapper
 * (design §2.1). It reports its own failures as values and never by throwing.
 */

/** Outcome of one raw call: an error, or a text, or bytes, or nothing. */
export interface RawOutcome {
  /** The `BridgeErrorDto` of a failed call, as JSON text. */
  readonly error_json: string | undefined;
  /** The text of a successful call that gives text. */
  readonly text: string | undefined;
  /** A copy of the bytes of a successful call that gives bytes. */
  readonly bytes: Uint8Array | undefined;
  /** Gives the outcome's memory in the module back. */
  free(): void;
}

/** What crosses into the module: text, bytes or a turn number. */
export type RawArgument = string | Uint8Array | number;

/** The raw methods, one for each method of the dispatch core. */
export type RawMethodName =
  | "abi_version"
  | "handle_request"
  | "handle_transport_request"
  | "get_memory_statistics"
  | "load_scenario"
  | "get_scenario_summary"
  | "get_scenario_reference"
  | "get_asset_manifest"
  | "get_asset_png"
  | "start_match"
  | "get_match_status"
  | "close_match"
  | "get_render_data"
  | "get_observer_view"
  | "get_replay_fow_view"
  | "play_standard_ai_turn"
  | "plan_strategic_fallback"
  | "plan_theater_fallback"
  | "save_match"
  | "inspect_save"
  | "load_match"
  | "export_turn_bundle"
  | "import_turn_bundle"
  | "open_replay_from_match"
  | "open_replay_from_save"
  | "move_replay"
  | "get_replay_status"
  | "close_replay"
  | "record_staff_dispatch"
  | "set_memory_envelope"
  | "get_staff_records";

/** The exports object of one WebAssembly instance. */
export type RawModule = Record<RawMethodName, (...rawArguments: RawArgument[]) => RawOutcome> & {
  /**
   * The linear memory of this instance. The wrapper does not read it; a loader shows it so that
   * a holder can see when the engine has reclaimed it.
   */
  readonly memory?: WebAssembly.Memory;
  /** Gives up the slots of the instance. */
  free(): void;
};

/**
 * Makes a new WebAssembly instance with new linear memory and resolves to its raw module.
 * `wasmLocation` is absent for the `.wasm` file of the package's own build.
 */
export type LoadRawModule = (wasmLocation?: string | URL) => Promise<RawModule>;
