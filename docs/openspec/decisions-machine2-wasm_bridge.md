# Machine 2 decision ledger — Cut 14 `wasm_bridge`

Decisions here are Elephant decisions under the owner's standing delegation, never human approval, unless an entry says the owner said so. Blind reviewers do not read this file.

## DEC-M2-154 — Design of `wasm_bridge` drafted and promoted

**Owner's direction (2027-01-01):** "Start the UI cuts / Lift the hold: design, review and build Cut 14 wasm_bridge, then 15 and 16". Branch `cut-14-wasm-bridge` off `goal-mode` at `306294c`.

**Owner's note on the shared desktop (2027-01-01):** another session on this machine plays a real game with the mouse. The owner said to take a look and, after the report, "ok you are free to continue then". The Elephant's own rules from that: browser trials only in the desktop app's browser pane, in background tabs; no whole-desktop control; long builds at low priority with fewer jobs while that session works.

**How the draft was made.** Three helper agents collected facts by reading (the roadmap and triage rows, the Rust and TypeScript surfaces, the tool versions). The Elephant decided the Phase 1 questions; a drafting agent wrote the text from those decisions; the Elephant read the whole draft against the code and changed it before promotion.

**Phase 1 questions answered by the Elephant:**

1. **Mode.** Roadmap cut, archetype `module`. No evaluation scope: the cut has no language-model behaviour.
2. **The first goal is a usable product.** G-1 says what a person can do with this module alone, and the goals carry numbers on the real pack (192 x 108 hexes). A missed number needs a design amendment; it is not accepted in writing.
3. **The verified consumer wins over the roadmap text.** `initWasm(options)` resolves to an instance with `abiVersion()`, `handleRequest()` and `free()`, as `packages/llm-orchestrator` already declares, and not `initWasm(): Promise<void>` with `abi_version()`. The design says it supersedes the brief here, on the number of envelope messages, and on code generation for a fifth crate.
4. **Two families of operations on one instance.** The existing envelope, unchanged, through `handleRequest`; everything the envelope lacks as typed methods. Structured values cross as JSON text and bytes as copies; 64-bit values as strings. `serde-wasm-bindgen` is not used.
5. **The live match is a `match_protocol::MatchSession`**, served by the bridge's own adapter, because the shared host ends a turn without a key. The bridge makes the key (`turn-<turn_seq>`) and seals a match that is won inside a turn by itself.
6. **Local sides.** A match is started with the sides this host plays; reads for other sides are refused. The design says plainly what the bridge cannot do: in a single-player game both sides are local, and keeping the AI's view from the person is the client's duty.
7. **Render data as revision-cached chunks with a view epoch** (RSK-047), not a change stream.
8. **Standard AI:** one call plays and closes a power turn; two planner calls serve the orchestrator's fallback; the package ships a ready fallback policy. The hand-off notes of `standard_ai` are applied inside the bridge.
9. **No worker in the package.** The instance is synchronous; the worker is `web_client`'s.
10. **Saving at any time.** `match_protocol` saves only between turns, so the bridge keeps the container of the last boundary and adds the open turn as a draft.
11. **New root DTOs change `PROTOCOL_ABI_VERSION`.** This is a coordinated change: the generated files change on both machines, and one pinned digest in a test of `packages/agent-prompts-and-memory` takes the new value.
12. **External boundaries.** Versions checked from the crates.io API and the tools' own documents. Two points about `wasm-pack` found no document and are tagged `UNVERIFIED_LIVE_ASSUMPTION`; the build tries them first, with a fallback that keeps the outputs the same. No probe of an outside service was needed.

**Conflicts between the decisions and the code that the drafting agent reported, and the rulings:**

| Conflict | Ruling |
| :--- | :--- |
| A pack has no display names for nations, unit types or tech tracks | The reference data gives identifiers; the client makes the labels. Reported to the owner as a gap of the pack that the screens of Cut 16 will show. |
| A save is refused in the middle of a turn | The boundary save (point 10). A function in `match_protocol` that returns the last boundary's container would be cleaner; it is a deferred option and a request to Machine 1 in the hand-off notes. |
| `init_match` has no field for local sides | A match started through the envelope has all playable sides local; only `startMatch` restricts them. |
| Nobody would close a match that is won inside a turn | The bridge seals it before the winning call returns. |
| The orchestrator recovers only from `WebAssembly.RuntimeError` | The dead-instance error is typed and also of that class. |
| `match_protocol` forbids a replay of an unfinished match | The bridge refuses a save without a victor; the browser trial uses a finished save that the Node script makes. |
| The brief allows code generation on four crates | `wasm_bridge` is the fifth; no generator is in the `.wasm`. |
| `fog_of_war` refreshes the whole map after each change | The invariant for CINV-8 says exactly what follows the viewport (the chunks built and sent) and what does not. |
| The replay cache default of `match_protocol` is 16 MiB | The bridge's default is 64 MiB, as the review of Cut 12 suggested, and a caller can set it. |
| An AI error followed by a refused end of turn | Elephant's change to the draft: after `playStandardAiTurn` the match is never left with an open turn. It is at a clean boundary, ended, or closed; the restore from a boundary save that the draft had was removed as a path nobody would test. |
| Garrison actions of the fallback never reach the orchestrator's own action list | The design says a client restores from bridge saves only. |

**Assumptions of the drafting agent that the Elephant accepts:** one current instance per JavaScript context; the option `wasmLocation`; typed methods throw `WasmBridgeError`; the default `match_id` is `match-<seed>`; a poisoned session is restored at once; the save file with an open turn starts with `OHWB`; three methods for staff dispatches and memory banks (without them a loaded game loses what a language-model staff remembers); the fallback policy at `./fallback-policy`; one `pnpm` build command.

**Numbers that are guesses until the build measures them:** render data (G-3), the AI in a browser (G-5), replay times (G-7), memory (G-8), and save and load on `wasm32` (G-6). The design lists them as the first things the build tries.

**Stage approvals.** Stages 1 to 3 approved by the Elephant and the draft promoted to `docs/openspec/specs/wasm_bridge/design.md`.
