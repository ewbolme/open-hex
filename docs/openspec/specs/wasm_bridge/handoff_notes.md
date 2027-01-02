# Hand-off notes: `wasm_bridge`

These notes are for the cuts that build on the bridge (`map_renderer`, `web_client`), for Machine 1
as the owner of `match_protocol` and `tactical_executor`, and for whoever reports on the product.
The design (`design.md` in this folder) is the contract; these notes carry what the build measured
and what a user of the bridge must do.

## What this cut delivers, and what it does not

The cut delivers the whole game as one WebAssembly module with a typed TypeScript wrapper:

* `@open-hex/wasm-bridge` exports `initWasm`, `createTransportModule`, `createSharedRestore`,
  `WasmBridgeError` and `InstanceDeadError`. Node gets `dist/index_node.js`, every other
  environment `dist/index_web.js`.
* `@open-hex/wasm-bridge/fallback-policy` exports `createStandardAiFallbackPolicy`, the ready
  fallback policy for the orchestrator that plans with the Standard AI.
* One instance holds at most one scenario, one live match and one replay. It plays a person's
  orders, whole Standard AI turns and LLM staff turns, saves and loads, imports and exports turn
  bundles for play by e-mail, and gives views and map data for drawing.
* `open-hex-match-host` is the same match over JSON lines for the command line. It has no Standard
  AI opponent, no save file and no replay.

It does **not** deliver an opponent worth playing. The Standard AI behind `playStandardAiTurn` is AI
version 1: it plays legal turns and games end, but it plays badly (see the hand-off notes of
`standard_ai`). Every report on the product must say so until the cut `ai_play_quality` has changed
it.

## How to build and try it

| Step | Command, from the repository root |
| :--- | :--- |
| Build the package and what it needs | `pnpm --filter "@open-hex/wasm-bridge..." run build` |
| Its tests | `pnpm --filter @open-hex/wasm-bridge run test` |
| The story of G-1 in Node, with all figures | `cd packages/wasm-bridge && node --expose-gc trials/node_story.mjs ../../scenarios/europe_atlantic <output directory>` |
| The browser trial | `cd packages/wasm-bridge && node trials/browser/serve.mjs <that output directory> <scratch directory>`, then open the address it prints |

The build needs, on every machine that runs `pnpm -r run build` or `pnpm -r run test`:

* the Rust toolchain of the repository with the target `wasm32-unknown-unknown`;
* `wasm-pack`;
* the program `wasm-bindgen` in exactly the version that `Cargo.lock` names (now 0.2.130). The build
  checks this first and stops with a message that names both versions and the install command.

The build uses no network. It runs `wasm-pack` without `wasm-opt`, so the release `.wasm` file is
10.7 MB. A server that compresses it sends much less; shrinking the file itself is open work.

## Duties of the client

This is the complete list of what a client of the bridge must do. The section of the design in
brackets explains each duty.

1. Run the instance in a worker (§2.9.2).
2. Run the orchestrator in the thread that holds the instance (§2.9.2).
3. Give an orchestrator that shares the instance `createTransportModule()`, and own and free every
   instance, also one made after a trap (§2.2.1).
4. When the client starts matches itself, do not let the orchestrator send `init_match` (§2.2.1).
5. Stop a staff turn in flight, and wait until it has ended, before any planned call that replaces
   the match or closes its turn (§2.2.1).
6. After a recovery, and until a staff turn still in flight has ended, run nothing else over its
   transport and take no new handle from its transport module (§2.2.1).
7. After a staff turn that failed or was stopped, decide from the state of the match, by the table
   of §2.5.1, whether to do nothing, run it again or finish the turn. When it leaves the
   orchestrator's transport poisoned, make a new one before the next staff turn (§2.5.1).
8. Give the ready policy the same transport module as the orchestrator it serves (§2.5.3).
9. After making a fresh instance on purpose, load the match through the shared restore function, or
   make a new orchestrator transport, before the next staff turn (§2.2.1).
10. After each staff turn, store every dispatch and every changed memory bank. After a load or a
    restore, read them back and give the banks to the orchestrator (§2.2.11).
11. Show text from packs and language models as plain text (§2.8).
12. Show a person the client's own text for an error, chosen by `code` (§2.7.2).
13. Tell the person, ahead of that text, when the orders of a turn are gone or the match was closed
    (§2.7.2).
14. After a restore after a trap, tell the person that everything since the kept save is lost and
    where the match now stands, turn and power (§2.9.4).
15. Tell the person, with the counts, when a load left out saved orders or records or did not reach
    the saved state hash, and, when `draft_discarded` is set, that the saved open turn's orders are
    gone (§2.6.3).
16. When a load fails because the draft cannot be replayed (`SAVE_FORMAT_INVALID` for a save that
    `inspectSave` reports with `has_draft`), offer a load with `discard_draft` and say that it gives
    up the orders and staff dispatches of the saved open turn (§2.6.3).
17. Keep the AI side's view and report from the person (§2.8).
18. Keep saves private, and offer turn bundles, never saves, for play by e-mail (§2.8).
19. Before releasing a turn bundle to the opponent, keep a save outside the instance that holds the
    closed turn. Before offering a kept save older than a released bundle, warn the person that
    loading it splits the match from the opponent's (§2.2.9).
20. Keep a save outside the instance at the start of a person's turn, again when that turn has
    closed and before AI or staff turns start, and before opening any save file while the open
    match has state that is in no kept save (§2.9.4).
21. Own the recovery after a trap: restore from that save through one function made by
    `createSharedRestore`, used in the client's own recovery path and in the `restoreSession`
    callback it supplies, without waiting for a staff turn in flight, and then ask `initWasm()` for
    the instance again (§2.9.4).
22. After any envelope error, and after every staff turn that ends in a failure and before anything
    else with the match, call `getMatchStatus()`, compare the pair of `generation` and `view_epoch`
    with the one held before, and load the last save when the match was closed (§2.3.4).
23. Stop retrying a turn that is discarded a second time, or that fails to close again after a
    restore, and offer an earlier save (§2.3.4).
24. After `playStandardAiTurn` discarded the turn or closed the match, pass that turn with
    `end_turn` and do not call it again (§2.5.1).
25. Pass a High Command's standing orders again in each turn to keep them in force (§2.5.1).
26. When `saveMatch` fails with `SAVE_TOO_LARGE`, tell the person that the save could not be made
    (§2.6.2).
27. When the seal of a won turn keeps failing, offer the person the last save kept outside the
    instance (§2.3.2).
28. Drop the render cache with the instance (§2.4.1).
29. Pan and redraw from the render cache while nothing has changed (§2.4.2).
30. Restore from bridge saves only (§2.5.2).
31. Copy the `.wasm` file into the client's own output, or keep it beside the glue code (§2.9.3).

## Practical points for `map_renderer` and `web_client`

* **One bare import.** The built package imports `@open-hex/protocol-types` by its package name
  (in `dist/instance_keeper.js`). A browser cannot resolve that by itself. A page can use an import
  map; a worker cannot. So the client needs a bundler, or a build step or server that rewrites this
  one import to an address. The trial's `scratch_copy.mjs` shows the rewrite.
* **Where the `.wasm` file is.** By default the web wrapper loads `web/wasm_bridge_bg.wasm` beside
  its glue code. When the client's build moves the file, pass its address as
  `initWasm({ wasmLocation })`. The server must send it as `application/wasm`.
* **Map data is large the first time.** The whole map for one side is about 10.1 MB of JSON when
  the client holds no chunk (84 chunks, 20,736 hexes, about 480 bytes for a hex). After that a read
  sends only changed chunks: 11 kB when nothing changed, 136 kB after one order. Ask for a viewport
  for the first picture when the whole map is not needed: a viewport of 48 by 32 hexes is about
  1.2 MB. Always send `held_chunks`; it is required, and empty when nothing is held.
* **Names for people.** A pack carries no display names for nations, unit types or technology
  tracks. The client shows identifiers until a later cut adds names.
* **The version constant.** `PROTOCOL_ABI_VERSION` is now
  `461980c49b543575e48e2a5c3ee77391f5dafa83325412c22892d929a27e8183`. `initWasm` refuses a module
  whose version differs from the one the TypeScript types were generated with (`ABI_MISMATCH`).
* **No deadline on the loading of the module.** `initWasm` waits as long as the browser takes to
  fetch and compile the `.wasm` file, and later calls wait behind a load that has not settled. The
  client sets its own deadline and treats a load that does not settle as a page that failed to
  load. A deadline inside the package is left to `web_client`.
* **The ready fallback policy does not report what it catches.** When a planner call throws an
  error that does not say the turn is gone, `createStandardAiFallbackPolicy` answers with the
  trivial policy and keeps no trace of the error. A programming error then looks like an ordinary
  "hold". `web_client` designs the client's log and should add a way to report such an error.

## Measured figures

Measured on 2027-01-02 with the release build on the real pack `europe_atlantic` (192 by 108
hexes), on a desktop with a Ryzen 5 3600X. "Browser" is a worker in the desktop app's browser pane
(Chromium); "Node" is Node 22. The goals are judged by the browser worker; the memory across fresh
instances is judged in Node.

| Goal | What was measured | Browser worker | Node | Limit |
| :--- | :--- | ---: | ---: | ---: |
| G-2 | `loadScenario` | 257 ms | 155 ms | 1000 ms |
| G-2 | `startMatch` | 29 ms | 9 ms | 500 ms |
| G-3 | Whole map for one side, no chunk held: time | 63 ms | 100 ms | 250 ms |
| G-3 | Whole map for one side, no chunk held: size | 10.1 MB | 10.1 MB | 12 MB |
| G-3 | Whole map, every chunk held, nothing changed | 5 ms, 11 kB | 6 ms, 11 kB | 60 ms, 200 kB |
| G-3 | Whole map right after one order | 9 ms, 136 kB | 10 ms, 136 kB | 80 ms, 400 kB |
| G-4 | Validate and apply one ground move | 6 ms | 4 ms | 100 ms |
| G-5 | Standard AI power turn, median of a whole game | 214 ms | 259 ms | 500 ms |
| G-5 | Standard AI power turn, worst of a whole game | 1113 ms | 1287 ms | 3000 ms |
| G-6 | `saveMatch` at the end of a whole game | 491 ms | 537 ms | 3000 ms |
| G-6 | `loadMatch` at the end of a whole game | 878 ms | 1049 ms | 3000 ms |
| G-6 | `saveMatch` and `loadMatch` inside a person's first turn | 36 ms, 90 ms | 36 ms, 79 ms | 3000 ms |
| G-7 | Opening the replay of a finished game from its save | 1070 ms | 1145 ms | 3000 ms |
| G-7 | Slowest step forward in the replay | 134 ms (12 steps) | 214 ms (all 590 steps) | 1000 ms |
| G-8 | Linear memory after each of ten load, play and close cycles | 73 MiB, no growth | 73 MiB, no growth | 1024 MiB, 5 % growth |
| G-8 | Resident memory, instance 5 to instance 20 of twenty fresh instances | not judged here | no growth (97 to 134 MiB) | 256 MiB growth |
| G-8 | Peak linear memory with a whole game, its replay and a second load open | 145 MiB | 145 MiB | 2048 MiB |

Other figures of the same runs:

* A whole game of Standard AI against Standard AI is 590 power turns and ends in round 108 of 150
  with a victor. It takes about three and a half minutes.
* The save file is 46 kB at the start of a match and 1.06 MB at the end of a whole game. The file
  is compressed; the 54 MB that the design names is its JSON body before compression.
* The whole map is 84 chunks. One order changed one chunk.
* The scenario archive is 119 kB. The release `.wasm` file is 10.7 MB.

The first size of G-3 was 10 MB in the design before it was measured and is 12 MB now. The hexes
alone are 9.9 MB of JSON, so the old limit could not be met on this map. The time of that read is
well inside its limit. Whether 10 MB is too heavy for the first picture of a real map page is for
`map_renderer` to find out; a viewport read and the binary format of the design's deferred options
are the two ways out.

## The two effects of the version change

This cut registers its root DTOs for code generation, so `PROTOCOL_ABI_VERSION` changes.

1. **Saved command-line sessions are refused.** A session that the Node command-line program of
   `@open-hex/llm-orchestrator` saved before this cut carries the old version and is refused on
   resume. Start such a match again.
2. **The stdio host must be rebuilt.** A binary of `open-hex-stdio-host` built before this cut
   answers with the old version, and the orchestrator refuses it. Rebuild it with
   `cargo build -p tactical_executor --features stdio-host`.

## For Machine 1

* **`match_protocol` has one new method.** `MatchSession::last_clean_turn_save_bytes` gives a save
  of the last clean boundary while a turn is open, and the same content as `to_save_bytes`
  otherwise. It only reads the session, and the container format is unchanged. The bridge needs it
  to save inside a person's turn. Its tests are `crates/match_protocol/tests/last_clean_turn_save.rs`
  and `src/unit_tests/last_clean_turn_save.rs`; the new row is in Section 2 of the crate's design,
  marked "Added by Cut 14".
* **`tactical_executor` has three additive changes.** The shared host answers the executor's
  "match ended" with `TACTICAL_ERROR` and `fow_error_code: MATCH_ENDED` (before, the code was
  `null` in this one case). `EngineTransportHost::from_engine_with_stage2_actions` makes a host for
  a caller that keeps the count of stage 2 actions itself. The JSON-lines loop of the stdio host is
  public as `run_json_lines_loop` with `JsonLineAnswer`. Section 2 of the crate's design says so,
  marked "Added by Cut 14" and "Amended by Cut 14".
* **Two more additive changes after the code review.** `tactical_executor` now holds the reading
  of a host program's arguments and the `--abi-version` answer (`HostProgramMode`,
  `host_program_mode`, `write_abi_version`, feature `stdio-host`), and `open-hex-stdio-host` uses
  them; its behaviour and messages are unchanged. `match_protocol` has the public function
  `scan_text_for_credentials`, which runs the scan of a dispatch's text on any text; the bridge
  uses it to refuse a summary with a credential before it cuts the summary to 2,048 bytes.
* **One duplication in `match_protocol` is left for you.** `last_clean_turn_save_bytes` fills nine
  of the twelve fields of the save container the same way as your `to_save_bytes`. One shared
  private method would remove the copy, but it changes your existing method, so this cut did not
  touch it.
* **The workspace build and test need more tools.** From this cut on, `pnpm -r run build` and
  `pnpm -r run test` build the `.wasm` file and the program `open-hex-match-host`. Every machine
  that runs them needs the tools listed under "How to build and try it".
* **Windows is not verified.** After your review the package's build runs the TypeScript compiler
  through Node, and the build script test is skipped on Windows. Neither was run on Windows.
  Please run `pnpm -r run build`, `pnpm -r run test` and
  `cargo test -p wasm_bridge --features match-host` there.
* **Two files of yours still name the old version.** `docs/openspec/goal-progress.md` (line 13) and
  `docs/openspec/elephant-decisions.md` quote `5fabccb3…da5a`. This cut does not edit them.
* **Generated files changed.** `packages/protocol-types/generated/**` and
  `crates/tactical_executor/src/protocol_abi.rs` are regenerated, and
  `packages/agent-prompts-and-memory/tests/schema_and_validator.test.js` pins the new version.

## Known limits

* **AI staff and a discarded turn.** When a turn is discarded, the memory banks that the AI staff
  stored during it stay stored. The session keeps only the latest bank of a power.
* **Theater results never report the end of the match.** `match_ended` of a theater result is
  always false in this release; the client reads the victor from `getMatchStatus()`.
* **Some error paths have no test that reaches them.** No public call breaks a session the way
  an engine fault would, and none makes a planner of the Standard AI fail. So three paths are
  checked by reading only: a restore that fails after such a fault (the match is then closed), a
  garrison order that breaks the engine, and a failing strategic planner. A failed directive plan
  is tested inside the crate. A way to provoke such faults in `match_protocol` or `standard_ai`
  would close the gap. The two time limits of the build tools (a `wasm-pack`, `tsc` or
  `wasm-bindgen --version` call that does not end) are also checked by reading only.
  Three more paths cannot be reached, because the module never produces their input, and are
  checked by reading only: the wrapper's `INTERNAL_ERROR` for module text that is not JSON or for
  a missing text or missing bytes; and the step that restores the session after a refused turn
  bundle, which is a second line of defence because `match_protocol` leaves the session unchanged
  on a refusal.
  `SAVE_TOO_LARGE` is tested for a save at a turn boundary only; a save with an open-turn draft
  passes the same single size check, which is checked by reading.
* **Thirteen wire types have a thin type comment.** The request and reply types of the Standard
  AI, the replay, the staff records, the render data and the scenario summary carry a type
  comment that names only the type and its design section; their fields are documented. The
  comment is copied into the generated schemas, so a better sentence changes
  `PROTOCOL_ABI_VERSION`. Write the thirteen sentences with the next change of the wire types.
* **Reference data decodes hex identifiers itself.** The city list of the reference data reads
  hex identifiers with its own copy of the decoding in `sim_core`, on a pack that the loader has
  validated. `map_renderer` should move it to `sim_core`'s function when it works on that data.
* **The command line is smaller than the browser.** `open-hex-match-host` has no Standard AI
  opponent, save file or replay.
