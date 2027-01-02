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

## DEC-M2-155 — Design review of `wasm_bridge`, iteration 1: triage

**Review.** Seven lenses answered (the operability lens is omitted for a module); dispatch `batch; peak 4/4; eligible 7`. Verdict PASSED: no blocker, 38 major, 32 nit, 70 findings `REV-001` to `REV-070`.

**A breach of blindness.** Two reviewers reported that they opened this ledger, which blind reviewers must not read; both say no finding rests on it, and the coordinator told the later reviewers to skip such files. The next iteration tells the reviewers beforehand not to open the decision ledgers or the peer notes.

**How the findings were sorted (Elephant decisions).** The rule is the owner's for an MVP: fix what matters for a usable product, defer or reject the rest and list it.

| Group | Findings | Decision |
| :--- | :--- | :--- |
| Who owns the instance | 003, 015, 033 | Accepted. The client owns the instance. The package exports a module for the orchestrator whose handle only detaches on `free()`, so shutting the orchestrator's transport down cannot end the person's match. Making a fresh instance retires the former one and releases its memory. |
| Package wiring | 001, 002 | Accepted. The orchestrator is not edited; tests pass the module in; the package declares its workspace dependencies and builds them first. |
| Sides | 004 to 007, 034 | Accepted. `end_turn` is refused for a side that is not local; bundle import is the named exception; a draft of a side that is not local is refused at load; the design says that local sides guard against mistakes, not against the holder of the page; play by e-mail needs its own match identifier. |
| Recovery | 008 to 010, 013, 014, 016, 047, 048, 051 to 053 | Accepted. A discarded turn stops the orchestrator's turn; a client learns of it from the match status; the client must keep a save outside the instance and restores from it after a trap; any foreign exception from the module marks the instance dead; memory across instances is measured. |
| Turn keys | 011 | Accepted in part: the limit is stated (keys are unique among turns this bridge closed; no other host exists). No alternative key is built. |
| The envelope host | 017, 019, 035 | Accepted in part: the contract is "the shared host's answers, except for the stated bridge rules", the build reuses the shared host where that compiles, and one request script runs through both. After the end of a match, changing requests are answered with the code the orchestrator recognises. |
| The boundary save | 018 | Kept. `MatchSession` cannot be copied and its crate belongs to Machine 1, so the cleaner function is a request to Machine 1. |
| Contracts a caller could misread | 012, 020 to 027, 041 to 046, 049, 050 | Accepted: the turn numbering of `match_protocol` (closed turns count from 1) is stated once; error classes, field types, the unsealed end of a match and the stages of a power turn are defined; the theater fallback is idempotent per theater and power turn. |
| The version change | 028 | Accepted: the design says that saved CLI sessions are refused and the stdio host must be rebuilt; there is no migration because nothing has been released. |
| Verification | 029 to 031, 037, 062, 070 | Accepted: the browser trial plays a whole game and the memory cycles; missing deliverable rows are added; the DTO rows become one. |
| Left to the build | 040, 054 to 060 | Deferred to implementation. |
| Rejected | 061 | `wasm-pack` stays, as the roadmap settled. |
| Rejected | 067 | The coverage table keeps one row per identifier, which the build reads. |
| Small text points | 032, 036, 038, 039, 063 to 066, 068, 069 | Accepted. |

**One conflict between reviewers, settled by reading the code.** `REV-019`: the shared host answers a plan execution after the end with a tactical error without a code (`crates/tactical_executor/src/host.rs`), and the orchestrator recognises only the code `MATCH_ENDED` (`packages/llm-orchestrator/src/browser/coordinator_helpers.ts`). The finding stands.
