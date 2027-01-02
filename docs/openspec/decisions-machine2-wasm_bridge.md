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

## DEC-M2-156 — Faults of earlier cuts are fixed at the source (the owner's decision)

**What the Elephant had done.** The design worked around every mismatch it found between earlier cuts inside the bridge and changed none of the earlier code, on the Elephant's strict reading of "never edit Cuts 1–9 crates" and "do not work on Machine 1's cuts".

**Owner's words (2027-01-01), after the Elephant listed the mismatches:** "you are allowed to fix all these things - that is normal".

**What changes (Elephant's plan under that permission):**

1. `tactical_executor`: the shared host answers "the match has ended" with the code that the TypeScript staff layer recognises, with a test in that crate. The bridge then needs no stated difference from the shared host.
2. `match_protocol` (Machine 1's crate): one additive function gives the save container of the last turn boundary while a turn is open. The bridge's cached boundary save, the method `prepareSave`, two status fields and the possible wait before the first order of a turn are removed from the design. The change is additive, its design is amended, and Machine 1 is told in the hand-off notes, because Machine 1 may be editing the same crate.
3. A host program over the bridge's own core lets the command line play the same full game as the browser; the old host stays a land-only program of `tactical_executor`, which cannot depend on the full engine.
4. Ending a turn with a key, closing a won match and checking local sides stay in the bridge: the earlier designs give them to the bridge, so they are not faults of the earlier code.

**The owner's second note (2027-01-01):** another AI is improving the gym and running tests. The Elephant checked this machine (no gym run, no second worktree in the repository folder) and told the owner which files of this cut could collide with that work: the root `Cargo.toml`, `Cargo.lock`, `tactical_executor`, `match_protocol`, and the serialized types of `standard_ai` that the bridge mirrors.

## DEC-M2-157 — Design review iteration 2: triage (Elephant decision, never human approval)

**Swarm.** Verdict PASSED, no blocker, 18 major and 31 nit findings, REV-071 to REV-119. Dispatch: `batch; peak 4/4; eligible 7; delivery`. Every reviewer received the rule not to open the ledgers, the peer notes or the progress file. One reviewer's file search returned three restricted file names; it reports that it opened none. Three reviewers made no statement either way.

**Upstream fixes (DEC-M2-156), sent as amendments of REV-018, REV-019 and REV-065.**

| Fix | Decision | Why |
| :--- | :--- | :--- |
| Save in the middle of a turn | `match_protocol` gets an additive method that writes the save container of the last clean boundary from the newest checkpoint. Memory banks in it are the latest ones. | The session keeps no older copy of a bank, and its own recovery already behaves this way. A second copy of every bank would change Machine 1's session state for a case (a discarded draft) that costs the staff only a memory of an undone turn. |
| "Match ended" in the shared host | Keep `TACTICAL_ERROR`, add the fog-of-war code `MATCH_ENDED`. | Smallest change; the staff layer reads only that code. |
| Command line plays the full game | A native program in the bridge's crate over the bridge's core; the old land-only host stays. | `tactical_executor` cannot depend on the full engine without turning the layering around. The command-line program already takes the host's path as an option, so the staff package is not changed. |

**Findings.**

| Group | Findings | Decision |
| :--- | :--- | :--- |
| One owner of recovery | REV-071 | Accepted, modified: the client owns recovery; a transport handle follows the current live instance and never retires a healthy one. |
| Staff turn and the match | REV-072, REV-073, REV-074, REV-090 | Accepted as client duties and one rule (a stopped staff turn can always be finished). No binding of handles to matches: a duty is enough for one page that owns both. |
| Draft loading | REV-075, REV-076, REV-101 | Accepted: digest, saved state hash with a report after loading, refusal of a draft that closes a turn, stated outcome of an engine fault. |
| Memory limits | REV-077, REV-078, REV-079, REV-080, REV-095 | Accepted: fixed replay cache budget and no request type, a bridge limit on save file size, a peak-memory goal, memory exhaustion named as a trap. |
| Ambiguous contracts | REV-081, REV-082, REV-083, REV-089, REV-096 to REV-100, REV-103, REV-104 | Accepted: each gets one stated rule. |
| What the person is told | REV-084, REV-085, REV-102 | Accepted as client duties. |
| Verification and workspace effects | REV-086, REV-087 | Accepted: the browser trial covers recovery, retirement and the version check; the new tool requirement of the recursive build is recorded and told to Machine 1. |
| Memory banks of a discarded turn | REV-088 | Accepted, modified: stated as kept (see the first table). |
| Smaller contract points | REV-091 to REV-094 | Accepted. |
| Left to the build | REV-105 to REV-108 | Deferred to implementation. |
| Wording and duplication | REV-109 to REV-119 | Accepted. |

No finding is rejected. None of these closes a finding by accepting a drawback that harms play; the one stated drawback (REV-088) costs the AI staff a memory of an undone turn and is repaired when the turn is played again.

**Next.** The changes are material (three upstream fixes and a new recovery rule), so a third review pass follows. It is the last one allowed by the owner's limit of three.

## DEC-M2-158 — Design review iteration 3: triage (Elephant decision, never human approval)

**Swarm.** Verdict PASSED, no blocker, 12 major and 18 nit findings, REV-120 to REV-149. Dispatch: `batch; peak 4/4; eligible 7; delivery`. Every reviewer received the read rule; no report says that it opened a restricted file. This was the third pass, the last one the owner's limit allows; the design goes to the build after its findings are applied.

| Group | Findings | Decision |
| :--- | :--- | :--- |
| After a failed staff turn | REV-120 | Accepted: the client finishes a stopped staff turn only when the same turn of the same power is still open. |
| After a trap | REV-121, REV-122, REV-124 | Accepted, two of them modified: instances are numbered, the lost-turn check compares the instance number together with the view epoch, and one shared restore per dead instance is exported as a small helper so that the client and the staff layer cannot load the save twice. The person is told what was lost. |
| Play by e-mail | REV-123, REV-129, REV-132, REV-133 | Accepted: a save before a bundle is released, a warning before an older save is loaded, a goal with a named check for two hosts that exchange turns, and the same side rules on load as on start. |
| Loading | REV-125, REV-128, REV-139 | Accepted as one report field and client duties. |
| Staff records | REV-126, REV-127 | Accepted, one modified: the bridge assigns the sequence, turn number and round of a staff dispatch, because the staff layer's own turn field holds the round; the client's duty to store and hand back the records is written down. |
| Command-line program | REV-130, REV-131, REV-134 | Accepted. The sentence "the same full game" was the Elephant's overstatement: the command line gets the full rules through the envelope but no Standard AI opponent, save file or replay. The design and the brief now say so, the three are listed as deferred options, and the real command-line program is run against the new host in a named check. This is a developer tool; the product is the browser client, so the gap does not harm play. |
| Smaller contract points | REV-135 to REV-138 | Accepted. |
| Left to the build | REV-140, REV-141, REV-142 | Deferred to implementation. |
| Wording and duplication | REV-143 to REV-149 | Accepted. |

No finding is rejected.

## DEC-M2-159 — Build of `wasm_bridge`: plan, Red phase and a first design amendment (Elephant decision, never human approval)

**Plan.** The dispatch core is plain Rust behind a fixed native surface (`wasm_bridge::BridgeCore`, one method per instance method of the design), so that native tests reach every rule; the export layer, the TypeScript wrappers and the native program follow. Tests are written by two Red workers, one for Rust and one for Node. The second is a fresh worker and not the first one continued, because the first had little context left; later Rust repairs go to the first and Node repairs to the second.

**A seam for the Node tests.** The package builds its entries from one internal function, `createBridgeRuntime(loadRawModule)`, and a loader for each output. Tests give that function a loader that wraps the real one, which is how they simulate a trap, a foreign exception and another version without any hook made only for tests.

**Early trials (design §4.3.4), in a scratch directory.**

| Trial | Result |
| :--- | :--- |
| `wasm-pack` with networking disabled | Both targets build with `--mode no-install` and cargo's `--offline`. |
| Fresh instance in Node after a real trap | Works. Deleting the cache entry alone leaked every instance (4 GiB after 20 instances of 200 MiB); a new `createRequire` for each instance releases them (resident memory flat). |
| Fresh instance for the web output | The generated loader keeps one instance for the life of the page. A build step that wraps it into a factory gives each instance its own state; under Node resident memory stays flat. The browser confirms it in the practical trial. |
| A trapped instance | Still answers calls after an `unreachable` trap, so only the wrapper can mark it dead (INV-12). |

**Amendment of the design before the tests are locked.** The first Red worker reported points that the design left open or stated wrongly. Each is a clarification and none changes a goal, so no new review pass is run.

| Point | Decision |
| :--- | :--- |
| "A garrison victory" | No garrison action can end a match in this release. The design now speaks of a victory inside the turn, and says that `match_ended` of a theater result is `false` in this release; the field stays. |
| An engine fault inside `execute_theater_plan` | The shared host answers a success that carries a halt. The bridge answers an envelope error whenever it restored the boundary or closed the match during a request, because the actions such an answer lists are gone. |
| A theater that is not the active power's | `INVALID_REQUEST`, nothing changes. |
| A draft dispatch the container already holds | Not stored again and not counted as dropped. |
| `controlling_major_power_id` of a major power's nation | That power's own identifier, as the engine holds it at the start. |

Left as the implementation decides, with no contract change: which of `ENGINE_ERROR` and `MATCH_PROTOCOL_ERROR` refuses a scenario that cannot be played (the layer that refuses names it), and a match that is already decided when it starts.
