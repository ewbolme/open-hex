---
sdd_spec_id: SPEC-wasm_bridge
sdd_review_verdict: PASSED
sdd_iteration: 1
review_dispatch: "batch; peak 4/4; eligible 7; delivery"
sdd_timestamp: '2027-01-01'
responsive_agents:
  - sdd-egm-gr-zoom-out
  - sdd-egm-gr-comprehension
  - sdd-egm-gr-boundary
  - sdd-egm-gr-hostile-critic
  - sdd-egm-gr-codebase-details
  - sdd-egm-gr-implementation-readiness
  - sdd-egm-gr-conciseness
dropped_agents: []
---

# Goldfish Review Swarm Report: The Whole Game as One WebAssembly Module (`wasm_bridge`)

## Executive Summary

* **Verdict:** PASSED. No reviewer raised a Blocker. There are 38 Major and 32 Nit items, and the Major items still need triage.
* **Rows:** 70 in total (Table 1: 53, Table 2: 7, Table 3: 1, Table 4: 9).
* **Main clusters in Table 1:**
  * How this package meets `@open-hex/llm-orchestrator` (REV-001, REV-002, REV-003, REV-008, REV-019).
  * Recovery after a restore, a trap or a key collision (REV-010, REV-011, REV-013, REV-014).
  * Which side may do what (REV-004 to REV-007).
  * Contracts a caller cannot read unambiguously (REV-009, REV-012, REV-020 to REV-027).
  * Verification that cannot show what it claims (REV-029 to REV-031).
* **🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)**
* **Blindness note:** The Zoom-Out and Boundary reviewers report that they opened `docs/openspec/decisions-machine2-wasm_bridge.md`, which says blind reviewers do not read it. Both say no finding relies on it, but their reviews were not fully blind. The three reviewers dispatched afterwards were told to skip such files.
* **Not verified by the synthesizer:** Claims about existing code are as the reviewers reported them. REV-019 has a conflicting reviewer statement.
* **Context:** The brief is too large to read in one pass, so it was read in the ranges that hold the non-goals, triage rows and cut notes. No `architecture_triage_log.md` exists beside it.

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-001 | 🟡 Major | Boundary, Codebase Details, Implementation Readiness | **Hazard**: The orchestrator's optional import of `@open-hex/wasm-bridge` will still not resolve in this workspace (§2.1, G-10). | Decide between module injection through `wasmModule` and a declared dev dependency, and correct the "now resolves" claim. | ACCEPTED | §2.1 claim corrected: the orchestrator is not edited and its bare import can resolve only in a package that depends on both. G-10 is checked in this package's tests through `wasmModule` (§1.3, §4.3.1). |
| REV-002 | 🟡 Major | Codebase Details, Implementation Readiness, Boundary | **Hazard**: The new package declares nothing that resolves its type imports or orders its build, so the one build command fails from empty `dist/` folders (§2.5.3, §2.9.3, G-11). | Declare the two workspace dependencies and make the build command build them first. | ACCEPTED | §2.9.3 declares both dependencies and the optional peer; the one build command builds workspace dependencies first and must succeed from empty `dist/` folders. |
| REV-003 | 🟡 Major | Boundary, Hostile Critic | **Hazard**: Shutting down the orchestrator's transport frees the shared instance and destroys the person's match (§2.2.1, §2.2.3). | Define who owns `free()`, or give the transport a handle whose `free()` only detaches. | ACCEPTED (MODIFIED) | §2.2.1: the caller that made an instance owns it; `createTransportModule()` gives the orchestrator a borrowed handle whose `free()` only detaches. Added to §2.9.3 and §4.1. |
| REV-004 | 🟡 Major | Boundary | **Hazard**: `end_turn` is not refused when the active side is not local, which can fork an e-mail match and leak the opponent's reports (§2.3.1, §2.8). | Refuse `end_turn` for a non-local active side and test every envelope request in that state. | ACCEPTED | §2.3.1: `end_turn` is refused with `INVALID_REQUEST` for a non-local active side, as is every envelope request that changes the match or reads a non-local side's private data. Table-driven check in §4.3.1. |
| REV-005 | 🟡 Major | Boundary | **Hazard**: The rule that every change for a non-local active side is refused also forbids `importTurnBundle` (§2.8, §2.2.9). | Name bundle import as the exception and say whether it may apply a local side's turn. | ACCEPTED | §2.8 names `importTurnBundle` as the one way a non-local side's turn enters the match, applying recorded steps that `match_protocol` verifies. |
| REV-006 | 🟡 Major | Boundary | **Hazard**: Nothing says what happens to a saved open turn whose side is missing from the new `local_sides` (§2.6.3). | Refuse such a draft unless `discard_draft` is set. | ACCEPTED | §2.6.3: a draft of a side not among `local_sides` is refused with `SIDE_NOT_LOCAL` and the old match stays open, unless `discard_draft` is set. Error added to §2.2.8. |
| REV-007 | 🟡 Major | Boundary | **Hazard**: INV-2 and §2.8 promise an isolation that `saveMatch` followed by `loadMatch` with both sides bypasses. | State that `local_sides` only guards against client mistakes, and exempt save bytes from INV-2 by name. | ACCEPTED | §2.8 says `local_sides` guards against mistakes and is no protection against the person who holds the page. Invariant: INV-2 covers method answers for the match as started or loaded; save bytes are exempt. |
| REV-008 | 🟡 Major | Boundary | **Hazard**: The ready fallback policy catches every throw, so a discarded turn is silently replaced and the turn goes on (§2.5.3, §2.3.4). | Return a failed orchestrator result when the error says `turn_discarded` or `match_closed`. | ACCEPTED | §2.5.3: `turn_discarded` or `match_closed` gives a non-retryable failed `OrchestratorResult`; any other throw gives the trivial policy's result. The policy never throws. |
| REV-009 | 🟡 Major | Comprehension, Boundary | **Hazard**: An envelope caller can learn of a discarded turn or a closed match only by reading message text (§2.3.4, §2.7.2). | Give a signal a program can test, for example a changed `view_epoch` or `MATCH_NOT_OPEN` from `getMatchStatus`. | ACCEPTED | §2.3.4: after an envelope error a client calls `getMatchStatus()`; `MATCH_NOT_OPEN` means closed, a higher `view_epoch` means the open turn was discarded. Message text is for a developer's log. |
| REV-010 | 🟡 Major | Hostile Critic, Boundary | **Hazard**: A restore leaves the old boundary save in place, so a later save silently lacks staff memory (§2.3.4, §2.6.1). | Drop the boundary save on restore and require it to equal what a fresh save would return. | ACCEPTED | §2.6.1: every restore of §2.3.4 drops the boundary save; it is made again from the restored session when next needed. |
| REV-011 | 🟡 Major | Hostile Critic | **Hazard**: The key `turn-N` is unique only if this bridge closed every turn, and one collision blocks the match for good (§2.3.3). | Derive an alternative key on conflict, or refuse mismatched keys at load and import. | ACCEPTED (MODIFIED) | §2.3.3: keys are unique among turns this bridge closed; a foreign key collision fails the close with `IDEMPOTENCY_CONFLICT`. Alternative key and foreign-key check deferred in §3.3. |
| REV-012 | 🟡 Major | Comprehension, Hostile Critic | **Hazard**: The design never says whether a turn's number is the closed count or the count plus one (§1.4, §2.3.3). | State the numbering once and say which number each field and key uses. | ACCEPTED | §1.4: closed turns are numbered from 1, `turn_seq` counts closed turns, the turn being played is `turn_seq + 1`; each key, field and argument is assigned its number. |
| REV-013 | 🟡 Major | Hostile Critic | **Hazard**: A trap destroys the match and the boundary save together, and no client duty requires a copy outside the instance (§2.7.2, §3.1). | Say that nothing survives a trap, add the duty to export saves, and describe how a session is restored. | ACCEPTED | New §2.9.4 describes restore after a trap; §3.1 adds the duty to keep a save outside the instance. Everything since that save is lost. |
| REV-014 | 🟡 Major | Hostile Critic, Implementation Readiness | **Hazard**: The trap recovery check does not say how a trap is produced or that a real match is restored (G-10, §4.3.1). | Trap in mid-match, compare the state hash after restore, and say whether the trap is real or simulated. | ACCEPTED (MODIFIED) | G-10 and §4.3.1: simulated mid-match trap, real fresh instance, restore and state-hash equality. A real trap only in the §4.3.4 trial, from a scratch build. |
| REV-015 | 🟡 Major | Zoom-Out, Hostile Critic | **Hazard**: The memory of freed, dead or replaced instances may never be released, and "former instance is not freed" may be false (§2.2.1, §2.2.3). | Require the wrapper to drop every reference and say what old objects do after a new instance is made. | ACCEPTED | §2.2.1 retire rule replaces "not freed". Invariant: One live instance per JavaScript context; a retired, freed or dead instance holds no reference to its memory in the wrapper (INV-8). |
| REV-016 | 🟡 Major | Hostile Critic, Zoom-Out | **Hazard**: G-8 runs its cycles inside one instance, so it cannot detect memory kept across instances. | Add repeated fresh-instance and trap cycles measured at process or tab level. | ACCEPTED (MODIFIED) | G-8 gains twenty instance cycles in Node with forced garbage collection, at most 256 MiB growth from cycle 5 to 20 (a guess measured first); Node row of §4.3.3 updated. |
| REV-017 | 🟡 Major | Zoom-Out | **Hazard**: The bridge writes a second envelope host although the shared one can run over a recorded match (§2.3.1). | Delegate to `EngineTransportHost` over the recording engine, or state the real reason for a separate adapter. | ACCEPTED (MODIFIED) | §1.2 and §2.3.1: answers equal the shared host's except for stated bridge rules; delegate to it over the recording engine when that builds (trial in §4.3.4); conformance check in §4.3.1. |
| REV-018 | 🟡 Major | Zoom-Out | **Hazard**: The boundary save adds a cache, a method, two fields and a client duty in place of one small function in `match_protocol` (§2.6.1, §3.3). | Add that function in this cut, or record in §3.3 why crate ownership rules it out. | ACCEPTED (MODIFIED) | Boundary save kept. §3.3 names crate ownership as the deciding reason and what an amendment removes once the function exists; the request goes into the hand-off notes (§3.1). |
| REV-019 | 🟡 Major | Codebase Details | **Hazard**: A garrison action that wins the match makes the orchestrator's next `execute_theater_plan` fail the turn (§2.3.1, §2.5.2). | Answer it with `ENGINE_ERROR` and `MATCH_ENDED` before calling the executor, and test the sequence. | ACCEPTED | §2.3.1: after the end every changing envelope request answers `ENGINE_ERROR` with `MATCH_ENDED` before the executor, a stated difference from the shared host. Sequence check in §4.3.1. |
| REV-020 | 🟡 Major | Comprehension | **Hazard**: The error classes for dead and freed instances contradict the rule that typed methods throw `WasmBridgeError` (§2.2.2, §2.7.2). | Declare and export both classes, and say what `handleRequest` and `initWasm` throw. | ACCEPTED | §2.7.2 declares `WasmBridgeError` and `InstanceDeadError`, both exported by the main entry, and what each entry point throws; the errors rule of §2.2.2 is corrected to match. |
| REV-021 | 🟡 Major | Comprehension | **Hazard**: The state "won but not sealed" is not described, and `sealed` means two different things (§2.3.2, §2.9.1). | Define the field apart from "closed turn" and add the state with its allowed methods. | ACCEPTED | `sealed` means the match has ended and its last turn is closed (§1.4). §2.3.2 and §2.9.1 add "ended, not sealed": local reads work, no orders, reads that cross sides wait for the seal; `saveMatch`, the won turn's export and `openReplayFromMatch` retry it; `getMatchStatus` does not. |
| REV-022 | 🟡 Major | Comprehension | **Hazard**: `planTheaterFallback` changes the match despite its name, so a retry or preview records real steps (§2.5.2). | Rename it, or state the change and the retry behavior in the §2.2.7 row. | ACCEPTED (MODIFIED) | Name kept. §2.2.7 and §2.5.2 say first that it changes the match and is not a preview. Each theater's result is kept for the power turn; a repeated call returns it and applies nothing. |
| REV-023 | 🟡 Major | Comprehension | **Hazard**: The error list of `planTheaterFallback` omits errors the design itself requires (§2.2.7). | Add the stage violation and the boundary-save errors. | ACCEPTED | §2.2.7: `planTheaterFallback` lists `FOW_ERROR` (`STAGE_VIOLATION`), `MATCH_PROTOCOL_ERROR` and `ENGINE_ERROR`; `planStrategicFallback` adds `FOW_ERROR` and `ENGINE_ERROR`. |
| REV-024 | 🟡 Major | Comprehension | **Hazard**: `planner_error` has no shape and several DTO fields have no type (§2.5.2, §2.7.1). | Give each field a type and define the planner error object. | ACCEPTED | `planner_error` has the shape of `ai_error`. The untyped fields of §2.4.2, §2.5 and §2.7.1 take the types of the Rust types they mirror; no field is added for this. |
| REV-025 | 🟡 Major | Comprehension | **Hazard**: Error messages have no stated reader or required content (§2.3.4, §2.5.1, §2.7.2). | Name the reader and say what the discarded, closed, AI-error and version messages must convey. | ACCEPTED | §2.7.2: the reader is a client's developer; a message is fixed English saying what was refused and what the caller does next; a client shows its own text by `code`. Dead instance, discarded turn and closed match must name the next step. |
| REV-026 | 🟡 Major | Comprehension | **Hazard**: `ABI_MISMATCH` must name both versions, but messages are fixed text and no field holds them (§2.2.1, §2.7.2). | Add a field for the two values, or state the exception to fixed text. | ACCEPTED | `BridgeErrorDto` gains `module_abi_version` and `types_abi_version`, filled for `ABI_MISMATCH` (§2.7.2, §2.2.1). The message stays fixed text. |
| REV-027 | 🟡 Major | Comprehension | **Hazard**: Turn-structure terms that govern when calls succeed are never explained (§1.4, §2.3 to §2.5). | Add a short account of a power turn and one-line definitions. | ACCEPTED | §1.4 describes the stages of a power turn under the engine's names and defines the strategic stage and the Stage 2 validation view. |
| REV-028 | 🟡 Major | Implementation Readiness | **Hazard**: The version change also rejects every saved CLI session and an unrebuilt stdio host, which §2.1 does not say. | State these effects, the policy for old sessions, and whether match saves are affected. | ACCEPTED | §2.1: saved CLI sessions are refused and the stdio host must be rebuilt; no migration; match saves and turn bundles are not affected. Repeated in the hand-off list of §3.1. |
| REV-029 | 🟡 Major | Implementation Readiness | **Hazard**: The browser trial does not perform what G-5, G-6 and G-8 measure (§1.3, §4.3.3). | Add the whole game and ten cycles to the worker trial, or say which goals are judged in Node. | ACCEPTED | §4.3.3: the worker plays a whole game, saves and loads, replays it and runs the ten cycles in a fresh instance (also stated for G-8 in §1.3). G-2 to G-8 are judged in the worker; the memory measure across instances in Node. |
| REV-030 | 🟡 Major | Implementation Readiness | **Hazard**: The trial page, the `xtask` registration and the error classes have no Deliverable Status row (§4.1). | Add one row for each, or say the trial page is not committed. | ACCEPTED | §4.1 gains rows for the trial page, the `xtask` registration and the two error classes; §3.1 lists the trial page. |
| REV-031 | 🟡 Major | Implementation Readiness | **Hazard**: INV-6 is assigned to the linter tier, which cannot check typed errors or message content (§4.2). | Make its primary tier `unit` and keep the lint as a supporting check. | ACCEPTED | §4.2: INV-6 is `unit` with a hostile-input assertion; §4.3.1 names the lints as its supporting check. Amendment: INV-6 keeps the primary tier `unit`. Add one invariant to §2.10 for the static rule the design already states in §2.7.1 and §2.9.3: no code generator is in the module (the `wasm32` build of the crate contains neither `schemars` nor `ts-rs`), and the generated types and `PROTOCOL_ABI_VERSION` are current. Give it the next free number, cite RSK-079 there only if that identifier is not already cited elsewhere in the design (each RSK identifier appears once; move the citation rather than repeat it), and give it a row in §4.2 with the primary tier `linter` and the policy Deterministic Assertion, checked by the `cargo tree` and `xtask check` commands of §4.3.1. After the change every tier used in §4.1 must occur in §4.2. |
| REV-032 | 🟢 Nit | Boundary, Comprehension, Conciseness | **Hazard**: `ARCHITECTURAL_DIVERGENCE`: §1.2 lists three departures from the brief but omits synchronous methods, JSON header DTOs and `RenderDataDto`. | List them with a reason each and correct the count. | ACCEPTED | §1.2 item 3 adds the three departures with a reason each. |
| REV-033 | 🟢 Nit | Boundary | **Hazard**: The design does not say the orchestrator must run in the same thread as the instance (§2.9.2). | State it and add it to the client duties. | ACCEPTED | §2.9.2 and §3.1: the orchestrator runs in the instance's thread. §2.9.3: the package declares its transport shapes itself, so the main entry imports nothing from the optional peer. |
| REV-034 | 🟢 Nit | Boundary | **Hazard**: The default `match_id` lets bundles of two matches with one seed pass each other's identity checks (§2.2.5). | Require `match_id` when not every playable side is local. | ACCEPTED | §2.2.5 and `StartMatchRequestDto`: required then, else `INVALID_REQUEST`; the default stays when every playable side is local. |
| REV-035 | 🟢 Nit | Boundary | **Hazard**: No check shows that the bridge's envelope answers match the shared host's (§2.3.1, §4.3.1). | Run one request script through both hosts and compare. | ACCEPTED | §4.3.1 names the conformance check once: one script of envelope requests, natively, over the same engine state; equal answers apart from the bridge rules. §2.3.1 refers to it. |
| REV-036 | 🟢 Nit | Boundary | **Hazard**: Free text from packs and models reaches the page with no client duty to render it as plain text (§3.1). | Add the duty and name the fields. | ACCEPTED | §2.8 and §3.1: text from packs and models is shown as plain text, never markup; §2.8 names the fields. |
| REV-037 | 🟢 Nit | Zoom-Out | **Hazard**: The surface for language-model fallback and staff records serves no measurable goal (§1.3). | Add a goal for fallback and staff memory, or defer the surface. | ACCEPTED (MODIFIED) | Surface kept. G-10 and §4.3.1 add: a failed model call gets the Standard AI's orders, and dispatches and memory banks read back equal after save and load. |
| REV-038 | 🟢 Nit | Zoom-Out | **Hazard**: `getObserverView` and `getReplayFowView` have no named consumer (§2.2.6). | Name the consumer, or leave them out until it asks. | ACCEPTED | §2.2.6 names `web_client`'s end-of-match screen and replay viewer for their side panels; the map is drawn from `getRenderData`. |
| REV-039 | 🟢 Nit | Zoom-Out | **Hazard**: Node 22 reaches end of life in April 2027 and §2.11 does not record it. | Record the date and list the upgrade as a repository follow-up. | ACCEPTED | §2.11 records April 2027 with its source, not fetched anew; §3.3 lists the move to the next LTS line as not this cut's. |
| REV-040 | 🟢 Nit | Zoom-Out | **Hazard**: The two unverified `wasm-pack` assumptions can be settled from its source (§2.11). | Replace the tags with the sources and keep the offline check. | [DEFERRED_TO_IMPLEMENTATION] | The tags stay until the build's trial of §4.3.4 settles both with networking disabled; a run on the build machine is stronger proof than a reading of the tool's source. No change to the design. |
| REV-041 | 🟢 Nit | Comprehension | **Hazard**: §2.8 says every read of a non-local side is refused, but some are allowed after the end. | Qualify the sentence. | ACCEPTED | §2.8: the refusal holds until the match has ended and is sealed; afterwards the reads that §2.2 names for such a match are allowed for any side. |
| REV-042 | 🟢 Nit | Comprehension | **Hazard**: The state table implies `shutdown` or `closeMatch` can move "No scenario" to "Scenario loaded" (§2.9.1). | Correct the table. | ACCEPTED | §2.9.1: `closeMatch` and `shutdown` lead to "Scenario loaded" only from a state with a match; in "No scenario" they change nothing. Amendment: in the 'Match open' row of §2.9.1 also name the staff record methods of §2.2.11, which need an open match. |
| REV-043 | 🟢 Nit | Comprehension | **Hazard**: The policy's handling of `match_ended` is not stated (§2.5.3). | Add a row for it. | ACCEPTED | §2.5.3: `match_ended: true` gives `policy_mode` with `hold`; the next changing request answers `MATCH_ENDED`, a victory inside the turn. |
| REV-044 | 🟢 Nit | Comprehension | **Hazard**: §2.2.2 says turn-bundle methods do not return parsed values, but `importTurnBundle` does. | Correct the exception. | ACCEPTED | §2.2.2: a turn bundle crosses as opaque JSON text in both directions; `importTurnBundle` returns a parsed report. |
| REV-045 | 🟢 Nit | Codebase Details | **Hazard**: `major_powers[].playable` has no source and would always be true (§2.7.1). | Drop the field or define it. | ACCEPTED | `playable` removed from `major_powers` (§2.7.1); it follows from the side's `playable_side`. |
| REV-046 | 🟢 Nit | Codebase Details, Implementation Readiness | **Hazard**: The strategic fallback call passes no `standingDirectives` for the policy to send (§2.5.3). | Name the source of each call and say how `null` is sent. | ACCEPTED | §2.5.3 names the source of `prior_standing_orders` for each seam call; none is sent when the strategic bank is `null`. |
| REV-047 | 🟢 Nit | Codebase Details | **Hazard**: A `RangeError` inside `handleRequest` does not start recovery on that call (§2.7.2). | Throw `InstanceDeadError` on the trapping call. | ACCEPTED | §2.7.2: any exception out of the module marks the instance dead and gives `InstanceDeadError` on that same call, with the original as `cause`. Arguments of wrong JavaScript types are refused before the module is called. |
| REV-048 | 🟢 Nit | Hostile Critic | **Hazard**: Some browsers report stack exhaustion with another error class, leaving a broken instance marked alive (§2.7.2). | Treat any exception from the module that is not the bridge's own as fatal. | ACCEPTED | Covered by the one rule of REV-047. Invariant: any exception thrown out of the raw module marks the instance dead (INV-12). |
| REV-049 | 🟢 Nit | Hostile Critic | **Hazard**: A rare import path restarts revisions without a new view epoch, leaving the map wrong (§2.4.1). | Raise the epoch on every applied import. | ACCEPTED | §2.4.1: every applied turn bundle raises the view epoch; §2.3.4 compares with the epoch held when the request was sent. |
| REV-050 | 🟢 Nit | Hostile Critic | **Hazard**: Stored records can exceed the 16 MiB draft limit, with no stated result for `saveMatch` (§2.6.2). | Enforce the limit when a record is stored, or define the error. | ACCEPTED | New code `DRAFT_TOO_LARGE` (§2.7.2, §2.2.8, §2.6.2): no save is written, the match is unchanged, the client ends the turn and saves at the boundary. |
| REV-051 | 🟢 Nit | Hostile Critic | **Hazard**: If `end_turn` itself faults, the client has no rule for when to stop retrying (§2.5.1). | Say the match cannot continue and offer an earlier save. | ACCEPTED | §2.3.4 and §3.1: after a second discard of the same turn, or a failed close after a restore, the client stops retrying and offers an earlier save. |
| REV-052 | 🟢 Nit | Hostile Critic | **Hazard**: A turn close that fails without poisoning the session is undefined for a person's turn (§2.3.4). | Close the match and say so on every such path. | ACCEPTED (MODIFIED) | The match is not closed. §2.3.1: an `end_turn` the engine refuses while the session stays sound leaves the turn open and unchanged, and the error says why. |
| REV-053 | 🟢 Nit | Implementation Readiness | **Hazard**: The fresh-instance trial has no stated fallback (§4.3.4). | Say which contracts stay fixed and what may change without an amendment. | ACCEPTED | §4.3.4: the contract of §2.2.1 stays fixed and only the mechanism is open; if a target has none, the design is amended before the rest is built. |

#### REV-001: The orchestrator cannot import the new package
* **Scope**: §2.1 change table, G-10, §2.5.3.
* **What's Wrong**: The orchestrator declares the bridge only as an optional peer, and `pnpm-workspace.yaml` sets `autoInstallPeers: false`, so adding the package does not link it. The claim "its optional import now resolves" is therefore not supported, and the CLI `--engine wasm` would stay unavailable. If it did resolve, an existing test (`wasm_engine_transport.test.js`, lines 149 to 152) that expects failure without the bridge would break. RSK-090 names this hazard.
* **How to Fix**: Trade-off between two options. (a) Keep the orchestrator unchanged, make injection through `wasmModule` the contract, and verify G-10 that way. (b) Add the bridge to the orchestrator's `devDependencies` and list the changes to the test and lockfile, which also creates a package cycle.

#### REV-002: The new package cannot build from a clean checkout
* **Scope**: §2.5.3 last paragraph, §2.9.3, G-11.
* **What's Wrong**: The policy imports types from the orchestrator, declared only as an optional peer, so nothing makes them available. The wrappers need the built `@open-hex/protocol-types`. The stated build command builds neither, and nothing declared makes the orchestrator build first.
* **How to Fix**: Declare `@open-hex/protocol-types` in `dependencies` and `@open-hex/llm-orchestrator` in `devDependencies`, never the reverse link. Build with `pnpm --filter "@open-hex/wasm-bridge..." run build`.

#### REV-003: Transport shutdown destroys the live match
* **Scope**: §2.2.1 "One current instance", §2.2.3 `free()`, §3.1 client duties.
* **What's Wrong**: The client and the transport share one instance. `transport.shutdown()` always calls `free()`. Stopping the language-model staff, for example to change provider settings or hand a power to the Standard AI, loses the scenario, match, boundary save and replay. The design states the mechanism but not this result.
* **How to Fix**: Say that whoever created the match frees the instance, and pass the transport a `wasmModule` whose `free()` only releases that holder. At the least, add "save before shutting down the transport" to the hand-off duties.

#### REV-004: `end_turn` has no local-side rule
* **Scope**: §2.3.1 `end_turn` row, §2.8.
* **What's Wrong**: The list of refused requests omits `end_turn`, although §2.8 says every change for a non-local active side is refused. In an e-mail match it could seal an empty turn for the opponent, whose real bundle would then conflict. The answer also carries that side's event log and combat reports, which breaks INV-2.
* **How to Fix**: Add `end_turn` to the refused requests and add a test that sends every envelope request while the active side is not local.

#### REV-005: The general refusal rule forbids bundle import
* **Scope**: §2.8, §2.2.9.
* **What's Wrong**: Read literally, §2.8 refuses `importTurnBundle`, which exists to apply a non-local side's turn.
* **How to Fix**: Name it as the exception and state whether it may apply a turn of a local side.

#### REV-006: A draft for a non-local side is undefined
* **Scope**: §2.6.3.
* **What's Wrong**: A save can hold an open turn whose active side the caller does not list in `local_sides`.
* **How to Fix**: Refuse the load unless `discard_draft` is set.

#### REV-007: The isolation promise is stronger than the methods allow
* **Scope**: §2.8 bullets 1, 2 and 4; INV-2; `saveMatch`; `loadMatch`.
* **What's Wrong**: INV-2 says no answer holds both-sided data before the end, yet `saveMatch` returns the whole world, so the invariant cannot pass as a test. The opponent's view can also be obtained with the bridge alone: save, load with both sides local, then read. Later cuts would rely on a protection that does not exist.
* **How to Fix**: Say that `local_sides` is a guard against client mistakes, not access control, and that `loadMatch` trusts it. Exempt the opaque save bytes from INV-2 by name. Add a duty to store `local_sides` with a save. No guard inside the save file is proposed.

#### REV-008: The fallback policy hides a discarded turn
* **Scope**: §2.3.4, §2.5.2 garrison actions, §2.5.3.
* **What's Wrong**: A garrison action can hit an engine fault that restores the clean boundary. The policy catches the throw and returns the trivial result, losing the flag. The orchestrator then ends the turn and still reports the lost actions as committed and keeps memory based on them.
* **How to Fix**: Give the trivial result only for an ordinary planner failure. Turn `turn_discarded` or `match_closed` into a failed `OrchestratorResult`, and test it.

#### REV-009: Envelope callers cannot detect a discarded turn
* **Scope**: §2.3.4, §2.7.2.
* **What's Wrong**: Typed methods report two booleans. Through `handleRequest`, which carries all orders, the only signal is a sentence in the message, and nothing says how a closed match is signalled.
* **How to Fix**: Document a sequence that needs no message text, for example: after `ENGINE_ERROR` call `getMatchStatus`; a changed `view_epoch` means the turn was discarded and `MATCH_NOT_OPEN` means the match was closed. Say what the orchestrator path does.

#### REV-010: The boundary save goes stale after a restore
* **Scope**: §2.3.4, §2.6.1 event table, §2.6.2.
* **What's Wrong**: The restore clears the open turn but keeps memory banks and dispatches of closed turns stored during it. The event table has no restore row, so the old container counts as present and `saveMatch` returns it without those records. The state hash still matches, so nothing reports the loss.
* **How to Fix**: Add a row that drops the boundary save on restore. Say whether a memory bank set in the discarded turn is kept. Test store, fault, restore, save and load.

#### REV-011: Idempotency keys can collide and block a match
* **Scope**: §2.3.3, §2.2.9, §2.5.1 point 5, §2.6.2.
* **What's Wrong**: The design accepts saves and bundles from other hosts, and `match_protocol` accepts any well-formed key. A host that numbers differently can already hold the key the bridge will use. That turn then fails on every retry and after reload; for the AI it closes the match, and a winning turn can never be sealed.
* **How to Fix**: Either derive a deterministic alternative key on conflict, or refuse at load and import any `turn-N` key whose `N` differs from its record. Correct the uniqueness claim.

#### REV-012: Turn numbering is ambiguous
* **Scope**: §1.4, §2.2.9, §2.2.11, §2.3.3, `StandardAiTurnDto.turn_seq`, §2.6.
* **What's Wrong**: `turn_seq` is defined as a count but used to identify one turn. `match_protocol` numbers closed turns from 1, so the open turn is the count plus one. A client that copies `status.turn_seq` onto a dispatch is refused in the first turn and later files it under the previous turn.
* **How to Fix**: State that closed turns are 1 to `turn_seq` and the open turn is `turn_seq + 1`. Say which number goes into the key, the dispatch, the AI report and the draft, give the valid export range, and show the first turn.

#### REV-013: A trap loses everything held in the instance
* **Scope**: §2.6.1, §2.7.2, §2.9.1, §3.1, G-10.
* **What's Wrong**: The boundary save lives in linear memory and is lost with the match. `prepareSave` returns nothing, so a client following the listed duties may hold no bytes outside. The AI turn makes no boundary save on the ground that it is never interrupted, but a trap does interrupt it. The orchestrator's restore hook gets only a transport, which has no load message.
* **How to Fix**: State that recovery reaches only the last bytes from `saveMatch`. Require a client to keep such a save before a person's turn and before a run of AI turns. Describe restore as fresh instance, `loadScenario`, then `loadMatch`.

#### REV-014: The trap recovery check is underspecified
* **Scope**: G-10, §4.3.1.
* **What's Wrong**: G-10 requires recovery after a trap while INV-6 says no input causes a panic. The plan does not say whether the trap is real or simulated, or that a match in progress is restored.
* **How to Fix**: Trap in the middle of a real match and compare state hashes after restore. State how the trap is made; if test-only, say the shipped module does not export it.

#### REV-015: Instance memory may not be released
* **Scope**: §2.2.1 `forceFreshInstance`, §2.2.3 `free()`, §4.3.4 item 1.
* **What's Wrong**: Generated glue holds the WebAssembly instance in module variables, so dropping the wrapper object may keep up to 1 GiB alive. Recovery from memory exhaustion would then allocate a second large memory beside the first. The Zoom-Out reviewer also reports that the available reset mechanism retires the former instance, which would contradict "not freed".
* **How to Fix**: Require the wrapper to drop every reference when an instance dies or is freed, and define what older wrapper objects do. Add reclaim to the first build trial. If a runtime cannot reclaim, say so and recommend restarting the worker.

#### REV-016: G-8 cannot see cross-instance retention
* **Scope**: G-8. Related to REV-029.
* **What's Wrong**: The ten cycles run in one instance.
* **How to Fix**: Add repeated free, trap and fresh-instance cycles measured at process or tab level.

#### REV-017: A second envelope host duplicates the shared one
* **Scope**: §1.2 item 2, §2.3.1.
* **What's Wrong**: The stated reason (unkeyed `end_turn`) covers one request. `EngineTransportHost` is documented as shared with this cut, and `MatchSession::recording_engine_mut()` gives it an engine that records every step. A copy can drift from the host, although the design promises identical answers (RSK-037).
* **How to Fix**: Per call, build the host from the recording engine and handle only `init_match`, `end_turn`, `shutdown`, the local-side check and seal or poison handling in the bridge. See REV-054 for one trap. The reviewer did not compile this; if it cannot build, state why in §2.3.1.

#### REV-018: The boundary save stands in for one upstream function
* **Scope**: §2.6.1, `prepareSave`, `boundary_save_ready`, `boundary_save_bytes`, G-4, §3.3.
* **What's Wrong**: The session already keeps the last checkpoint and sealed records, so an additive method could return the boundary save on demand. The workaround also adds a failure mode (an order refused because a save failed) and a possible 3 s first order. The design (§3.3) and the brief's Cut 14 note record the change as a request to Machine 1.
* **How to Fix**: Either add the method in this cut and delete the cache, settling how it treats overwritten memory banks and evicted dispatches, or keep the design and name crate ownership as the deciding reason in §3.3.

#### REV-019: A garrison victory fails the turn
* **Scope**: §2.3.1, §2.5.2, §2.5.3.
* **What's Wrong**: The policy result cannot say the match is won, so the orchestrator calls `execute_theater_plan`. Per Codebase Details, the shared host maps the executor's "match ended" to `TACTICAL_ERROR` without `fow_error_code`, which the orchestrator does not recognize, so a won match ends in a fatal error.
* **Conflicting statement**: The Hostile Critic lists this path as sound, saying the orchestrator already treats the resulting `MATCH_ENDED` as a mid-turn victory. Check `host.rs` and `coordinator_helpers.ts` before deciding.
* **How to Fix**: State that the bridge answers this request after the end with `ENGINE_ERROR` and `fow_error_code: MATCH_ENDED`, as for `end_turn`, and test the sequence.

#### REV-020: Error classes are contradictory
* **Scope**: §2.2.2, §2.7.2, §2.2.1.
* **What's Wrong**: `InstanceDeadError` must be a `WebAssembly.RuntimeError`, so it cannot normally also be a `WasmBridgeError`. Nothing says whether `handleRequest` throws or answers on a freed instance, or which classes are exported.
* **How to Fix**: Declare both classes with their bases, export them, tell callers to use `details.code`, and define the dead and freed behavior of `handleRequest` and the rejection type of `initWasm`.

#### REV-021: The won-but-unsealed state is undescribed
* **Scope**: §1.4, §2.3.2, §2.5.2, `MatchStatusDto.sealed`, §2.9.1.
* **What's Wrong**: "Sealed" means any closed turn in the glossary but "match over and closed out" in the status field. With a failed seal a reader cannot tell what observer reads, saving, bundle export or replay do, or whether a failed retry in `getMatchStatus` throws.
* **How to Fix**: Rename or separately define the field (not as `match_closed`), add a state row, and say what each retrying method returns.

#### REV-022: A planning method changes the match
* **Scope**: §2.2.7, §2.5.2.
* **What's Wrong**: The sibling `planStrategicFallback` changes nothing, while this method records garrison steps.
* **How to Fix**: Make the change visible in the name, or state it with the retry behavior in the method's row.

#### REV-023: The planner error list is incomplete
* **Scope**: §2.2.7 against §2.5.2 and §2.6.1.
* **What's Wrong**: "The same errors" omits `FOW_ERROR` with `STAGE_VIOLATION` and the `MATCH_PROTOCOL_ERROR` from a failed boundary save.
* **How to Fix**: List them for `planTheaterFallback`.

#### REV-024: Fields lack types
* **Scope**: `planner_error`, `ai_error.code`, `SaveSummaryDto`, `ReplayStatusDto`, `TheaterFallbackRequestDto`.
* **What's Wrong**: These are public boundary contracts without types, and the only report of a planner failure has no shape.
* **How to Fix**: Add the types and define the planner error.

#### REV-025: Messages have no stated reader
* **Scope**: `BridgeErrorDto.message`, envelope messages, `ai_error.message`, `ABI_MISMATCH`.
* **What's Wrong**: A player might not learn that the open turn is gone or that an AI power stopped partway.
* **How to Fix**: Say whether a developer or a player reads `message`, what it must convey in these cases, and give one example. No exact wording is needed.

#### REV-026: The version values have no place
* **Scope**: §2.2.1, §2.7.2.
* **What's Wrong**: The rejection "names both values", yet `message` is fixed text and `BridgeErrorDto` has no field for them.
* **How to Fix**: Add the field or state the exception.

#### REV-027: Key turn terms are undefined
* **Scope**: §1.4, §2.3.1, §2.4.1, §2.5.
* **What's Wrong**: Strategic stage, Stage 2 validation view, theater, directives, standing orders, theater plan, High Command, garrison actions and "step" are not defined, and "step" also means a whole turn in replay.
* **How to Fix**: Add a short paragraph or diagram of a power turn (who enters each stage and what is allowed) and one-line definitions.

#### REV-028: Effects of the version change are missing
* **Scope**: §2.1 row `PROTOCOL_ABI_VERSION`.
* **What's Wrong**: Per the reviewer, `CliSessionFile.protocol_abi_version` is compared for exact equality, so all earlier CLI sessions fail with `SESSION_INTEGRITY_ERROR`, and the stdio transport refuses a host that was not rebuilt.
* **How to Fix**: Record both effects, decide the policy (for example refuse with no migration, rebuild the host), say whether match saves and bundles are affected, and repeat it in the hand-off notes.

#### REV-029: The trial cannot show three goals
* **Scope**: §1.3, §4.2, §4.3.3.
* **What's Wrong**: Times are to be measured in a browser worker, but the listed steps give one AI turn, one mid-turn save and one replay step. They cannot give a whole-game median and worst (G-5), end-of-game save and load (G-6) or ten cycles (G-8). No step in either environment runs the ten cycles.
* **How to Fix**: Add these runs to the worker trial, or amend §1.3 to say which goals are judged on Node figures. Name the ten-cycle run in §4.3.3.

#### REV-030: Promised deliverables are untracked
* **Scope**: §4.1 against §1.1, §2.1, §2.7.2, §3.1.
* **What's Wrong**: The build tracks work from this table. The browser trial page, the `xtask` registration with regenerated types and version, and `WasmBridgeError` with `InstanceDeadError` have no row.
* **How to Fix**: Add rows (page as `probe`, generated types as `linter`, error classes as `unit`), or say the page is throwaway.

#### REV-031: INV-6 is in the wrong verification tier
* **Scope**: §4.2, §4.1 crate row, §4.3.1.
* **What's Wrong**: Lints cannot check that any input gives a typed result or that no message repeats input, and say nothing about panics in called crates. The crate row also omits `linter`.
* **How to Fix**: Use `unit` with deterministic assertions as the primary tier, keep the lint, and add `linter` to the crate row.

#### REV-032: Departures from the brief are not all declared
* **Scope**: §1.2 item 3, §2.2.2, §2.4.2, §2.7.1.
* **What's Wrong**: The brief's cut block asks for async-wrapped entrypoints and `wasm-bindgen` header structs for `match_protocol` (RSK-125) and has the renderer consume `RenderSlice`. The design does otherwise without listing it.
* **How to Fix**: Add each with a one-line reason.

#### REV-033: Thread placement of the orchestrator is unstated
* **Scope**: §2.9.2, §2.5.3.
* **What's Wrong**: The transport calls `handleRequest` synchronously, so a worker proxy cannot serve it, while the planner interface allows a proxy.
* **How to Fix**: State that `createWasmEngineTransport` runs in the instance's thread.

#### REV-034: The default match identifier is unsafe for e-mail play
* **Scope**: §2.2.5.
* **What's Wrong**: Two matches with the same scenario and seed share identifier and starting chain.
* **How to Fix**: Answer `INVALID_REQUEST` when `match_id` is absent and not every playable side is local.

#### REV-035: Host parity is unverified
* **Scope**: §2.3.1, §4.3.1.
* **What's Wrong**: No verification row compares the two hosts. This matters less if REV-017 is accepted.
* **How to Fix**: Add a native test that runs one request script through both and compares, apart from listed differences.

#### REV-036: Untrusted text has no stated handling
* **Scope**: `display_name`, `license`, `attribution`, `prompt_key`, `label_key`, city names, `summary_text`.
* **What's Wrong**: CINV-5 binds the client to text-only rendering, but the hand-off list does not name these fields.
* **How to Fix**: Add the duty with the field names.

#### REV-037: Part of the surface has no goal
* **Scope**: §1.3, §2.2.11, §2.5.2, §2.5.3.
* **What's Wrong**: Nothing measures that a failed model call yields Standard AI orders or that staff memory survives a save.
* **How to Fix**: Add one such goal, or defer the surface to its first consumer.

#### REV-038: Two view methods lack a consumer
* **Scope**: §2.2.6.
* **What's Wrong**: `getRenderData` already serves observer and replay viewers. The brief's cut block does list `FowView` and observer projections among the bridge's outputs.
* **How to Fix**: Name the consumer in the design, or leave them out until asked for.

#### REV-039: Node end of life is not recorded
* **Scope**: §2.9.3, §2.11.
* **What's Wrong**: The pin is repository-wide, but the table is dated and marks Node "not checked". This conflicts in part with REV-066, which would remove unchecked rows.
* **How to Fix**: Record the date and list the upgrade as a follow-up without changing this cut's pin.

#### REV-040: Assumptions can be closed by reading the source
* **Scope**: §2.11, §4.3.4 item 4.
* **What's Wrong**: The reviewer reports that `wasm-pack` 0.15.2 uses a matching `wasm-bindgen` on the path before downloading and supports `wasm-opt = false`.
* **How to Fix**: Cite the sources in place of the two tags and keep the networking-disabled run for G-11.

#### REV-041: An absolute sentence in §2.8
* **Scope**: §2.8 against §2.2.11 and replays.
* **What's Wrong**: Staff records and replay views of any side are allowed after the end.
* **How to Fix**: Limit the sentence to the time before the end of a live match.

#### REV-042: The state table implies an impossible move
* **Scope**: §2.9.1.
* **What's Wrong**: `closeMatch` and `shutdown` are listed as entries to "Scenario loaded" even with no scenario.
* **How to Fix**: Say they lead there only when a scenario is loaded.

#### REV-043: `match_ended` is not handled in the policy table
* **Scope**: §2.5.3. Related to REV-019.
* **What's Wrong**: The table does not say what the policy returns.
* **How to Fix**: Add the row.

#### REV-044: Turn-bundle value rule is wrong for import
* **Scope**: §2.2.2, §2.2.9.
* **What's Wrong**: `importTurnBundle` takes opaque text but returns a typed report.
* **How to Fix**: Word the exception for bundle text only.

#### REV-045: A summary field without a source
* **Scope**: `ScenarioSummaryDto.major_powers[].playable`.
* **What's Wrong**: The scenario type has no such field, and validation puts every major power on a playable side.
* **How to Fix**: Drop it or define its meaning.

#### REV-046: The policy's directive source differs by call
* **Scope**: §2.5.3.
* **What's Wrong**: Only the theater call has `standingDirectives`. The strategic call has `strategicBank.active_standing_directives`, which may be `null`.
* **How to Fix**: Name both sources and send `null` as absent.

#### REV-047: `RangeError` recovery starts one call late
* **Scope**: §2.7.2.
* **What's Wrong**: The transport treats only `WebAssembly.RuntimeError` as a trap, so the rethrown `RangeError` returns a plain transport error.
* **How to Fix**: Throw `InstanceDeadError` on the trapping call.

#### REV-048: Trap detection depends on the browser
* **Scope**: §2.7.2, §4.3.3.
* **What's Wrong**: Firefox raises `InternalError` for stack exhaustion, and the trial covers only Chrome.
* **How to Fix**: Fail closed on any exception that is not the bridge's own typed error.

#### REV-049: Import can leave the render cache stale
* **Scope**: §2.4.1, §2.2.9.
* **What's Wrong**: If applying a bundle to the live engine diverges, the session swaps in a scratch engine whose revisions restart, and the call still reports `Applied`.
* **How to Fix**: Raise the view epoch on every applied import, at the cost of one full refresh.

#### REV-050: Draft size has no handled ceiling
* **Scope**: §2.6.1, §2.6.2, G-6.
* **What's Wrong**: Several 4 MiB memory banks stored in one open turn can pass 16 MiB.
* **How to Fix**: Refuse at storage time with a typed error.

#### REV-051: No stopping rule for a failing `end_turn`
* **Scope**: §2.5.1, §2.3.4.
* **What's Wrong**: A deterministic fault in end-of-turn processing would poison and restore on every retry.
* **How to Fix**: Say the client stops retrying and offers an earlier save.

#### REV-052: A non-poisoning close failure is undefined
* **Scope**: §2.3.1, §2.3.4, §2.2.2.
* **What's Wrong**: If the record commit fails after the engine advanced, the session is not poisoned, so no restore applies. The AI path closes the match; the envelope path says nothing. The reviewer rates it nearly unreachable.
* **How to Fix**: Apply one rule to every closing path.

#### REV-053: The first build trial has no fallback
* **Scope**: §4.3.4 item 1, §2.2.1, §2.9.3.
* **What's Wrong**: The fresh instance is a fixed contract, but nothing says what gives if the trial fails.
* **How to Fix**: State that `initWasm` and the exports hold, and that the glue target or `dist/nodejs/` contents may change.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-054 | 🟡 Major | Zoom-Out, Boundary | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The Stage 2 committed-action count is lost when a host is built over a recorded or loaded session. | Recompute it from the pending steps since the last `BeginStage2`. | [DEFERRED_TO_IMPLEMENTATION] | The build recomputes the count from the session's pending steps since the last entry into the strategic stage, whichever way the envelope is served, and tests it after a load of a draft made during that stage. No change to the design beyond the reason already named in §2.3.1. |
| REV-055 | 🟡 Major | Codebase Details | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` An `xtask` test that pins the exact set of exported types will fail when the new DTOs are registered. | Update its lists, or make it a subset check with a new exact test for this cut. | [DEFERRED_TO_IMPLEMENTATION] | The build updates that test's lists together with the registration of the new root DTOs; the test author owns the change. No change to the design. |
| REV-056 | 🟡 Major | Codebase Details | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` A mirrored enum named `NavalShipClass` would fail three tests that assert that file is absent. | Use another name such as `NavalShipClassDto`. | [DEFERRED_TO_IMPLEMENTATION] | The build gives the mirrored type another name and keeps those three tests unchanged. No change to the design. |
| REV-057 | 🟡 Major | Zoom-Out | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The build treats a second instance as open although the pinned `wasm-bindgen` has mechanisms for it. | Trial the reset function or `schedule_reinit()` after a real trap and keep the version pin. | [DEFERRED_TO_IMPLEMENTATION] | The first trial of §4.3.4 tries the mechanisms the pinned `wasm-bindgen` offers after a real trap before anything else. No change to the design. |
| REV-058 | 🟡 Major | Comprehension | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The Node story script has no exit codes or pass and fail report. | Use distinct exit codes and print each goal with value, limit and verdict. | [DEFERRED_TO_IMPLEMENTATION] | The build gives the script an exit code of 0 only when every step of the story succeeded and prints each goal's figure with its limit and a verdict. No change to the design. |
| REV-059 | 🟢 Nit | Zoom-Out | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` A tool version mismatch could lead `wasm-pack` to download. | Pass `--mode no-install` if `wasm-pack` stays. | [DEFERRED_TO_IMPLEMENTATION] | The build script passes the option that forbids installs if the trial of §4.3.4 shows it is needed; §2.9.3 already requires that the build fails rather than downloads. No change to the design. |
| REV-060 | 🟢 Nit | Comprehension | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` Two methods require a request object whose only field is optional. | Make the parameter optional. | [DEFERRED_TO_IMPLEMENTATION] | The wrapper makes the request parameter optional for such methods. No change to the design. |

#### REV-054: Stage 2 action count after reconstruction
* **Scope**: §2.3.1, §2.6.3, `get_stage2_delta_summary`, `finish_stage2`.
* **What's Wrong**: `EngineTransportHost::from_engine` resets the private `stage2_committed_actions` to 0, and a separate adapter must also rebuild the count after loading a draft made during Stage 2.
* **How to Fix**: Set it to the number of `ApplyAction` steps after the last `BeginStage2` in `session.pending_steps()`.

#### REV-055: Pinned export test
* **Scope**: `crates/xtask/tests/tactical_executor_codegen.rs`, §4.3.1.
* **What's Wrong**: It asserts exactly 21 schemas and 128 types, so `cargo test --workspace` fails.
* **How to Fix**: Handle it in the build as above.

#### REV-056: Enum name collision in generated types
* **Scope**: `ScenarioReferenceDto.naval_unit_types`.
* **What's Wrong**: `NavalShipClass` has no codegen derive and existing tests assert `ts/NavalShipClass.ts` is absent.
* **How to Fix**: Name the mirror differently.

#### REV-057: Mechanism for a fresh instance
* **Scope**: §4.3.4 item 1.
* **What's Wrong**: The reviewer reports two built-in options in 0.2.130: the `--experimental-reset-state-function` flag, which `wasm-pack` cannot pass through, and `handler::schedule_reinit()`. Both are experimental or hidden. The lifecycle contract is tracked in REV-015.
* **How to Fix**: Trial them on both targets. Replacing `wasm-pack` as the build is a separate matter, REV-061.

#### REV-058: Script result reporting
* **Scope**: §4.3.3.
* **What's Wrong**: A run that misses a target can exit like a clean run.
* **How to Fix**: Distinguish clean, failed behavior check and missed target, and name the failed check.

#### REV-059: Download guard
* **Scope**: §2.9.3.
* **What's Wrong**: Only an offline run would reveal a download.
* **How to Fix**: Add the flag so a mismatch fails.

#### REV-060: Optional request parameters
* **Scope**: `openReplayFromMatch`, `playStandardAiTurn`.
* **What's Wrong**: Callers must pass an empty object.
* **How to Fix**: Make the parameter optional.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-061 | 🟡 Major | Zoom-Out | **Hazard**: A proposal to make `cargo build` plus `wasm-bindgen` the primary build reopens the settled choice of `wasm-pack` (RSK-039, RSK-078). | Keep `wasm-pack`, with the design's existing fallback only if its assumptions fail. | REJECTED | `wasm-pack` stays the primary build, as the roadmap settled (RSK-039, RSK-078). The fallback of §2.11 applies only if one of its two assumptions fails. |

#### REV-061: Replacing `wasm-pack` as the build tool
* **Scope**: §2.9.3, §2.11.
* **What's Wrong**: The reviewer would promote the fallback build to primary to gain the reset flag and drop one tool, and notes this would be a divergence from the brief. RSK-039 accepts `wasm-pack` as a prerequisite and RSK-078 accepts its offline settings.
* **How to Fix**: No change unless the owner reopens the decision. The `schedule_reinit()` route in REV-057 needs no build change.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-062 | 🟡 Major | Conciseness | **Hazard**: The deliverable table repeats the 24 root DTOs of §2.7.1 as identical rows (§4.1). | Collapse them into one row unless the tooling needs a row per type. | ACCEPTED | §4.1: the per-type rows are one row, the generated types of the root DTOs of §2.7.1, tiers unit and linter. All other rows are kept. |
| REV-063 | 🟢 Nit | Conciseness | **Hazard**: Several passages nearly repeat rows of the invariant table (§2.4.2, §2.8, §2.9.1). | Delete the repeated sentences and keep those that define behavior. | ACCEPTED | The API-key bullet of §2.8, the first sentence of the last paragraph of §2.4.2 and the one-match sentence of §2.9.1 are deleted; rules that the invariants do not state are kept. |
| REV-064 | 🟢 Nit | Conciseness | **Hazard**: The hand-off bullet restates client duties specified elsewhere (§3.1). | Refer to the sections instead. | ACCEPTED (MODIFIED) | §3.1 holds the one complete list of client duties that the hand-off notes must carry, each in a few words with a reference to the section that specifies it, and none explained a second time. |
| REV-065 | 🟢 Nit | Conciseness | **Hazard**: The stdio host difference is recorded twice, once under "In Scope" (§3.1, §3.3). | Merge it into the §3.3 row. | ACCEPTED | The statement of the difference stays in §3.1; the §3.3 row gives the deferred option and its reason and refers to §3.1. Amendment: the stdio host belongs to `tactical_executor`, a finished crate of an earlier cut that this cut may not edit; it is not one of Machine 1's three crates. Correct the reason in the §3.3 row and any other sentence that calls it a crate of Machine 1. |
| REV-066 | 🟢 Nit | Conciseness | **Hazard**: Five version rows only copy repository pins and say "not checked" (§2.11). | Replace them with one sentence unless the template needs a row each. | ACCEPTED | §2.11: the five rows are one sentence under the table (the repository's pins, not compared with newer releases), which also keeps the version rule for `js-sys`. |
| REV-067 | 🟢 Nit | Conciseness | **Hazard**: The two right-hand columns of the coverage table always move together (§4.2). | Group the rows if the template allows it. | REJECTED | The coverage table keeps one row per identifier with both columns: the build and the structure check read it row by row. |
| REV-068 | 🟢 Nit | Comprehension | **Hazard**: "Envelope" means both the transport JSON and a memory bank. | Qualify or replace one use. | ACCEPTED | "Envelope" means only the transport's requests and responses. §1.4 says that a memory bank has the type `MemoryEnvelope`; that type and `setMemoryEnvelope` are named only where they are meant. |
| REV-069 | 🟢 Nit | Comprehension | **Hazard**: "Machine 1" is not defined (§3.1, §3.3). | Define it or name the owner of the crate. | ACCEPTED | §1.4 defines it once: two machines build this project in parallel; Machine 1 is the other one and owns `match_protocol`, `turn_engine` and `campaign_and_events`, which this cut may not edit. |
| REV-070 | 🟢 Nit | Implementation Readiness | **Hazard**: The hand-off notes have the tier `linter`, but no listed command checks Markdown (§4.1). | Use a manual check against the §3.1 list. | ACCEPTED (MODIFIED) | §4.1: the hand-off notes row has the tier `probe`, a manual check that the notes carry every duty of §3.1 and the figures the build measured; §4.3.3 says so in one row. Amendment: the manual check of the hand-off notes in §4.3.3 covers everything §3.1 requires of them: the client duties, the measured figures, the two effects of the version change, and the requests to Machine 1. |

#### REV-062: Repeated DTO rows
* **Scope**: §4.1 against §2.7.1.
* **What's Wrong**: The rows add no information, hide the few deliverables that differ, and can drift from §2.7.1. Implementation Readiness counted "all 24 DTOs have a row" as a passed check, so confirm the tooling first.
* **How to Fix**: One row for the root DTOs, their `xtask` registration and generated files.

#### REV-063: Invariants stated twice
* **Scope**: §2.4.2, §2.8, §2.9.1 against INV-5, INV-8, INV-11.
* **What's Wrong**: The same rules appear in prose and in §2.10.
* **How to Fix**: Delete the API-key bullet in §2.8, the first sentence of the last paragraph of §2.4.2, and the one-match sentence in §2.9.1.

#### REV-064: Duties restated
* **Scope**: §3.1.
* **What's Wrong**: Six duties are written out again. Several findings above add duties (REV-007, REV-013, REV-033, REV-036), so settle those first.
* **How to Fix**: Point to §2.4.1, §2.5.1, §2.5.2, §2.6.1, §2.8 and §2.9.2.

#### REV-065: Duplicate scope note
* **Scope**: §3.1, §3.3.
* **What's Wrong**: The paragraph under "In Scope" describes something out of scope.
* **How to Fix**: Merge into the deferred row and update the hand-off bullet's reference.

#### REV-066: Version rows without findings
* **Scope**: §2.11.
* **What's Wrong**: Copied pins can go stale. See REV-039 for the Node row.
* **How to Fix**: Keep the `wasm-bindgen`, `wasm-pack` and browser rows and both assumption notes.

#### REV-067: Redundant coverage column
* **Scope**: §4.2.
* **What's Wrong**: `probe` always means manual and the other tiers always mean deterministic.
* **How to Fix**: Group into three rows, or leave as is. REV-031 changes INV-6's tier.

#### REV-068: Overloaded "envelope"
* **Scope**: §1.4, `MemoryEnvelope`, `setMemoryEnvelope`.
* **What's Wrong**: The glossary meaning differs from the type name.
* **How to Fix**: Say once that a `MemoryEnvelope` is a memory bank and unrelated to the transport envelope.

#### REV-069: Undefined team term
* **Scope**: §3.1, §3.3.
* **What's Wrong**: Readers outside the team cannot tell what it means.
* **How to Fix**: Define it in §1.4.

#### REV-070: Tier without a check
* **Scope**: §4.1 `handoff_notes.md` row.
* **What's Wrong**: The tier names a check that does not exist.
* **How to Fix**: Use a manual check.

## Clean Architectural Passes

* **Operability:** 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Macro feasibility (Zoom-Out):** The architecture fits the problem in §1. Staying on `wasm-bindgen` 0.2.130 is sound. No platform feature makes the cut redundant.
* **Boundaries (Boundary):** No silent archetype downgrade, no direct state change past `MatchSession`, and pack, save and bundle bytes each have a named validating owner. The single-player visibility limit is stated honestly.
* **Codebase grounding (Codebase Details):** The instance contract matches the verified consumer, the needed `tactical_executor` and `match_protocol` calls exist (17 error codes), `RenderSlice` and `StaffDispatchDto` fields match, `AI_THREE_ROUND_STATE_HASH` exists, and the paths in §2.1 exist.
* **Resilience (Hostile Critic):** Replay moves keep revisions monotonic, the earlier slow save is fixed, and the accepted limits on sender authentication and save secrecy are declared. Its pass on the garrison victory path conflicts with REV-019.
* **Readiness (Implementation Readiness):** `sdd_impl_status` is present, §4.1 rows are unchecked and not duplicated, every G and INV identifier has a coverage row, `Eval Scope: None` is justified, and no walking skeleton is required.
* **Text economy (Conciseness):** No sample code beyond the diagram, no legalese layering and no sprawling defensive matrix.
