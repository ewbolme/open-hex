---
sdd_spec_id: SPEC-wasm_bridge
sdd_review_verdict: PASSED
sdd_iteration: 3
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
| REV-018 | 🟡 Major | Zoom-Out | **Hazard**: The boundary save adds a cache, a method, two fields and a client duty in place of one small function in `match_protocol` (§2.6.1, §3.3). | Add that function in this cut, or record in §3.3 why crate ownership rules it out. | ACCEPTED (MODIFIED) | Boundary save kept. §3.3 names crate ownership as the deciding reason and what an amendment removes once the function exists; the request goes into the hand-off notes (§3.1). Amendment (owner's decision to fix earlier cuts at the source): this cut adds the function to `match_protocol` and the boundary save is removed. New additive method `MatchSession::last_clean_turn_save_bytes(&self) -> Result<Vec<u8>, MatchProtocolError>`: it returns the save container of the last clean boundary while a turn is open, written from the session's newest checkpoint and the committed turn records; state hash and victor are the checkpoint's; staff dispatches are the prefix before the first unsealed one; memory banks are the latest ones (the session keeps no older copy). It refuses a poisoned session and a missing or stale checkpoint with existing error codes; no format change. Change the design accordingly: `saveMatch` with an open turn calls it and adds the draft; delete the boundary save cache, the §2.6.1 table and its rules, `prepareSave`, `boundary_save_ready`, `boundary_save_bytes`, the duty to call `prepareSave`, the condition in G-4, the statement that the first order of a turn may wait for a save, and the `MATCH_PROTOCOL_ERROR` 'boundary save could not be made' of the planner and step methods. The draft holds the steps and the unsealed dispatches of the open turn and no memory banks, because the container already holds the latest banks; say that `discard_draft` therefore keeps memory banks written during the discarded turn. After a load the bridge must not store again a dispatch that the container already holds. Rewrite §2.6 so that it reads as one coherent account, list the change in the §2.1 table of changes to what exists (`crates/match_protocol`: the new method, tests in that crate, and an amendment of `docs/openspec/specs/match_protocol/design.md`), remove the §3.3 row about this function, add a §4.1 row for the method, and put into the hand-off list of §3.1 that Machine 1 is told about the addition to its crate. Keep the client duty to keep a save outside the instance; a save at a clean boundary now costs a full save each time, so word the duty without the claim that it is free. Amendment 2 (confirmation): the draft holds every staff dispatch from the first unsealed one on, in order, so that a dispatch of a closed turn stored after an unsealed one is not lost. Keep the design as the previous batch wrote it on this point. Amendment 3: state in §2.6.1 what `last_clean_turn_save_bytes` does when no turn is open. It does not refuse: it returns a save with the same content as that of `to_save_bytes`, so that a load of either gives the same state hash. The tests in `match_protocol` cover both cases. |
| REV-019 | 🟡 Major | Codebase Details | **Hazard**: A garrison action that wins the match makes the orchestrator's next `execute_theater_plan` fail the turn (§2.3.1, §2.5.2). | Answer it with `ENGINE_ERROR` and `MATCH_ENDED` before calling the executor, and test the sequence. | ACCEPTED | §2.3.1: after the end every changing envelope request answers `ENGINE_ERROR` with `MATCH_ENDED` before the executor, a stated difference from the shared host. Sequence check in §4.3.1. Amendment (fix at the source): this cut changes `crates/tactical_executor/src/host.rs` so that the shared host answers the executor's 'match ended' with `TACTICAL_ERROR` and the fog-of-war code `MATCH_ENDED`, which the orchestrator recognises; a test in that crate covers it and the design of `tactical_executor` is amended. Remove the bridge-specific rule and the 'stated difference from the shared host' from §2.3.1: the bridge's answers after the end are the shared host's. Keep the check of the sequence garrison victory, then `execute_theater_plan`, in §4.3.1. Correct §2.5.3 and any other place that names `ENGINE_ERROR` for this case. List the change in the §2.1 table and add a §4.1 row. |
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
| REV-065 | 🟢 Nit | Conciseness | **Hazard**: The stdio host difference is recorded twice, once under "In Scope" (§3.1, §3.3). | Merge it into the §3.3 row. | ACCEPTED | The statement of the difference stays in §3.1; the §3.3 row gives the deferred option and its reason and refers to §3.1. Amendment: the stdio host belongs to `tactical_executor`, a finished crate of an earlier cut that this cut may not edit; it is not one of Machine 1's three crates. Correct the reason in the §3.3 row and any other sentence that calls it a crate of Machine 1. Amendment (fix at the source): the difference is removed instead of recorded. This cut adds a native program `open-hex-match-host` in `crates/wasm_bridge`, behind a feature that is never part of the `.wasm` build. It speaks the same JSON-lines framing as `open-hex-stdio-host` (whose line reader in `tactical_executor` is made public for reuse) and serves the envelope through the bridge's dispatch core, so the command line plays the same full game as the browser; every playable side is local, and a `directory_path` source is accepted natively. The Node command-line program is pointed at it with its existing option `--engine-bin` or the variable `OPEN_HEX_ENGINE_BIN`; `packages/llm-orchestrator` is not changed. The old host stays as the land-only program of `tactical_executor`, which cannot depend on the full engine. Replace the 'known difference that stays' paragraph of §3.1 and the §3.3 row by this, describe the program in Section 2 (one short subsection: invocation, framing, exit behavior as the old host), list the upstream edit in the §2.1 table, add it to §3.1 In Scope, §4.1 (tier unit) and §4.3.1 (one test that starts the program and plays a short script). |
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

## Iteration 2 Review Findings

### Executive Summary

* **Verdict:** PASSED. No reviewer raised a Blocker. There are 18 Major and 31 Nit rows, and the Major rows still need triage.
* **Rows:** 49, REV-071 to REV-119 (Table 1: 34, Table 2: 4, Table 3: 0, Table 4: 11).
* **Count:** 41 reviewer findings (14 Major, 27 Nit) became 49 rows, because bundled findings were split and repeated ones merged.
* **Strongest signal:** Zoom-Out, Boundary and Hostile Critic each found on their own that two parties can recover the same trap (REV-071).
* **Main clusters in Table 1:**
  * One instance shared between the client and the orchestrator (REV-071 to REV-074, REV-090).
  * Damaged or failing loads of the open-turn draft (REV-075, REV-076, REV-101).
  * Memory limits (REV-077 to REV-080).
  * Contracts a caller cannot read unambiguously (REV-081 to REV-083).
  * What the player is told (REV-084, REV-085).
  * Verification and effects on the workspace (REV-086, REV-087).
* **Earlier decisions:** No finding asks to reverse one, so Table 3 is empty. For REV-072, REV-088, REV-089 and REV-117, the suggested fix of an accepted iteration 1 finding named the point, but its recorded resolution and the design do not state it.
* **🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)**
* **Blindness note:** Implementation Readiness reports that one glob at the repository root, run without the exclusions, returned three file names from the restricted set, and that it opened none of them and received no contents. Codebase Details reports that one search of the spec folder returned a few lines of the iteration 1 report, which it did not rely on. Comprehension, Conciseness and Codebase Details say they opened no restricted file. Zoom-Out, Boundary and Hostile Critic make no statement.
* **Not verified by the synthesizer:** Claims about existing code are as the reviewers reported them.
* **Context:** The brief is too large to read in one pass, so it was read in the ranges that hold the invariants, non-goals and cut notes. No `architecture_triage_log.md` exists beside it.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-071 | 🟡 Major | Zoom-Out, Boundary, Hostile Critic | **Hazard**: After a client has restored a trapped match itself, the orchestrator's later recovery through its old handle replaces the healthy instance and reloads the last save (§2.2.1, §2.9.4). | State one owner of recovery, and test a trap in a typed method followed by a transport request. | ACCEPTED (MODIFIED) | State one owner of recovery, the client. A transport handle is not pinned: it always forwards to the current live instance of its JavaScript context. `forceFreshInstance` through the transport module never retires a live instance; it makes a fresh one only when the current instance is dead or absent. So after the client has restored a match, the orchestrator's next request works on the restored match and no second recovery replaces it; and when the orchestrator notices the trap first, its recovery makes the fresh instance and its `restoreSession` callback, which the client supplies, loads the save. Replace the earlier sentence that a handle stays on the instance it was made on. Add to §4.3.1 the check: a trap in a typed method, the client restores, then a transport request succeeds on the restored match. Amendment (confirmation): `currentPlanner` makes no instance; it returns the planner of the current live instance and fails when there is none. Keep the design as the previous batch wrote it on this point. Amendment 2 [OVERRIDE_CONTRADICTION] (replaces the sentence that a handle is pinned to no instance; decided with REV-122): a `TransportHandle` is bound to the generation of the instance that was live when the handle was made. Once that instance is dead or replaced, every request through the handle throws `InstanceDeadError`, as for a dead instance. The ready fallback policy is bound the same way (REV-094, amendment): it reaches the planner only through its `TransportModule`, on the instance of that module's newest handle, and makes no planner call once that instance is dead or replaced. The two protections of this finding stay: a forced fresh request through the transport module never retires a live instance, and the restore runs once per generation (REV-122). So a staff turn that was in flight when the client restored the match cannot change the restored match, neither through a request nor through the policy: its next request throws, the orchestrator's recovery gets a new handle from the transport module and calls `restoreSession`, which loads nothing a second time, and the turn ends with `WASM_RUNTIME_RECOVERED` and a usable transport, as the orchestrator ends every recovered trap. State two consequences in §2.2.1: the first staff turn over a transport made before a restore by the client fails once in this way even when no turn was in flight, and is then run again; and a client that makes a fresh instance on purpose loads its match through the shared restore function or makes a new transport before the next staff turn, because an older handle sends the next staff request into the recovery, which loads the kept save. Change the check of §4.3.1 accordingly: a trap in a typed method, the client restores; a request through a handle made before the restore throws; the recovery that follows loads the save no second time and leaves the state hash as it was; a request through a new handle works on the restored match. |
| REV-072 | 🟡 Major | Hostile Critic | **Hazard**: A save is required only at the start of a person's turn, so a trap in a following AI or staff turn rewinds the person's finished turn (§2.9.4, §3.1). | Add a duty to keep an outside save after the person's turn closes and before AI or staff turns start. | ACCEPTED | Extend the duty in §2.9.4 and §3.1: the client keeps a save outside the instance at the start of a person's turn and again when that turn has closed, before AI or staff turns start. |
| REV-073 | 🟡 Major | Hostile Critic | **Hazard**: A staff turn that is waiting for a model can send late orders, `end_turn` included, into a match the client has since loaded or replaced (§2.2.1, §2.3.1). | Bind a borrowed handle to its match and turn, or add a duty to stop the staff turn before any call that replaces the match or closes its turn. | ACCEPTED (MODIFIED) | No binding of handles to matches. Add the client duty to §2.2.1 and §3.1: before any call that replaces the match or closes its turn, the client stops the staff turn that is in flight and waits until it has ended. |
| REV-074 | 🟡 Major | Hostile Critic | **Hazard**: A staff turn that fails or is aborted after `begin_stage2` has no stated way forward, so a model-played power can stall the match (§2.3.4, §2.5.3, §2.6.3). | State a recovery rule and matching client duties for a stopped staff turn, and test it. | ACCEPTED | State the rule in §2.5 and the duty in §3.1: a stopped staff turn can always be finished. `playStandardAiTurn` plays from any stage and closes the turn; or the client sends `finish_stage2` when the turn is in the strategic stage and then `end_turn`. §4.3.1 names a check of both ways from a turn stopped after `begin_stage2`. Amendment: the orchestrator marks its transport unusable when a staff turn fails after `begin_stage2` (its `failTurn` poisons the transport unless the failure was a recovered trap). Add the client duty to §2.5 and §3.1: after a failed staff turn the client finishes the turn as stated and makes a new orchestrator transport over a new `TransportHandle` for the next staff turn. §4.3.1's check of the stopped staff turn includes a following staff turn over a new transport. Amendment 2: a staff turn that stopped before `begin_stage2` has changed nothing in the match; the client may simply run it again. The duty to finish the turn and to make a new transport applies to a staff turn that stopped after `begin_stage2`. Amendment 3: word the transport duty by the transport's state, not by the stage. Whenever a staff turn's failure leaves the orchestrator's transport unusable (the orchestrator reports it as poisoned; this includes a recovery that failed before `begin_stage2`), the client makes a new transport over a new `TransportHandle` before the next staff turn. A staff turn that stopped before `begin_stage2` with a usable transport may simply be run again. |
| REV-075 | 🟡 Major | Boundary | **Hazard**: The open-turn draft has no integrity check, so a damaged draft can load as a different legal turn without notice (§2.6.2, §2.6.3, G-6). | Add a digest over the draft and the state hash at the save, and report after loading whether that hash was reached. | ACCEPTED | In §2.6.2 the save file with a draft carries a SHA-256 digest of the draft's bytes, and the draft carries the state hash at the save. `loadMatch` refuses a draft whose digest does not match with `SAVE_FORMAT_INVALID`. `LoadMatchReportDto` gets `state_hash_matches: bool`: whether the state after the replayed draft has the saved hash. G-6 uses it. |
| REV-076 | 🟡 Major | Boundary | **Hazard**: Nothing says that a draft holding an `EndTurn` step is refused, although a draft must never close a turn (§2.6.3). | Refuse such a draft with `SAVE_FORMAT_INVALID` and test it. | ACCEPTED | In §2.6.3: a draft that holds a step which closes a turn is refused with `SAVE_FORMAT_INVALID`; §4.3.1 names the check. |
| REV-077 | 🟡 Major | Hostile Critic, Zoom-Out | **Hazard**: `cache_budget_bytes` accepts almost 4 GiB, which can exhaust the module's memory, and no consumer sets it (§2.2.10, §2.7.1). | Trade-off: either refuse values over a stated maximum, or fix the budget at 64 MiB and drop the request type. | ACCEPTED (MODIFIED) | Fix the replay cache budget at 64 MiB. Remove `OpenReplayRequestDto` and `cache_budget_bytes` everywhere (methods, §2.7.1 list, §4.1 count); the two methods that open a replay take no request object. |
| REV-078 | 🟡 Major | Hostile Critic | **Hazard**: A save body of up to 256 MiB is accepted beside a live match, so opening a large file can trap and destroy that match (§2.2.8, §2.2.10, §2.9.1). | Set a bridge limit on save size from the measurements of §4.3.4. | ACCEPTED (MODIFIED) | The bridge refuses a save file over 16 MiB with `SAVE_FORMAT_INVALID` before it decodes anything, in `inspectSave`, `loadMatch` and `openReplayFromSave`; the limit on the decoded body stays that of `match_protocol`. Say that the figure is set from the measurements of §4.3.4 (a whole game's file is about 0.7 MB) and add the measurement to that trial. Amendment: one rule for both directions. `saveMatch` never returns a file that `loadMatch` would refuse for its size: when the file would be over the 16 MiB limit, at a clean boundary or with a draft, it fails with `SAVE_TOO_LARGE`, and the loading methods refuse a file over the limit with the same code. `SAVE_TOO_LARGE` replaces `DRAFT_TOO_LARGE` everywhere. Say that this is reachable only with memory banks far above the orchestrator's default size of 64 KiB each (`match_protocol` accepts up to 4 MiB each), that the client then tells the person the save could not be made, and that §4.3.4 measures the file of a whole game with full default banks. Say also, once, that the limit on the file does not bound the decoded body, whose limit of 256 MiB is upstream's; the exception named in INV-6 and the outside-save duty cover that case. |
| REV-079 | 🟡 Major | Hostile Critic | **Hazard**: No goal limits peak memory with a whole-game match, its boundary save, an open replay and a load at the same time (G-8). | Add a peak-memory figure for the worst supported combination and measure it early. | ACCEPTED | Add a third measure to G-8: with a whole-game match, an open replay and a load of a whole-game save at the same time, linear memory stays at most 2 GiB. List it among the guesses that the build measures first and add it to §4.3.4. |
| REV-080 | 🟡 Major | Hostile Critic | **Hazard**: INV-6 promises a typed result or error for any input, but running out of memory on `wasm32` is a trap. | Name memory exhaustion as an exception handled by §2.9.4 and advise an outside save before opening a large file. | ACCEPTED | Name the exception in INV-6: exhausted memory is a trap and is handled as §2.9.4 says. Add to the duties: keep an outside save before opening a large file. |
| REV-081 | 🟡 Major | Comprehension | **Hazard**: `view_epoch` reads both as one counter per instance and as one per source, so opening a replay could look like a discarded turn (§2.3.4, §2.4.1). | State the model once, including the first match's value and that a replay never changes the live match's `view_epoch`. | ACCEPTED | State the model once in §2.4.1: one counter per instance. Each new generation of the live match (start, load, restore, applied bundle) and each opened replay takes the next value; the first match of an instance has 1. `MatchStatusDto.view_epoch` is the live match's value and `ReplayStatusDto.view_epoch` the replay's; opening or moving a replay never changes the live match's value. Make §2.3.4 agree. |
| REV-082 | 🟡 Major | Comprehension | **Hazard**: Unreadable `prior_standing_orders` are ignored by `playStandardAiTurn` and have no rule for the two planners (§2.2.2, §2.5.1, §2.5.2). | State one rule for all three methods and say whether the result reports unused orders. | ACCEPTED | One rule for `playStandardAiTurn` and both planners: a `prior_standing_orders` value that does not fit its type counts as none and the request is not refused for it. Each result gets `prior_standing_orders_used: bool`. Correct the 'unknown fields are refused' rule of §2.2.2 to name this one exception. |
| REV-083 | 🟡 Major | Comprehension | **Hazard**: `WasmBridgeInstance` names both the full object and the orchestrator's three-member shape, and the transport handle has no name (§2.2.1, §2.9.3). | Give the handle its own name and write both `initWasm` signatures with the right return type. | ACCEPTED | Name the borrowed handle `TransportHandle` (the three members `abiVersion`, `handleRequest`, `free`) and the module `TransportModule`. Write both signatures in §2.2.1: the package's `initWasm` resolves to `WasmBridgeInstance` (all methods); the transport module's `initWasm` resolves to `TransportHandle`. Use the names consistently in §2.9.3 and §4.1. |
| REV-084 | 🟡 Major | Comprehension | **Hazard**: A discarded turn and a closed match are not error codes, so client text chosen by `code` cannot tell the player that orders are gone (§2.7.2, §3.1). | Add a duty to tell the person in both cases, with this state taking precedence over the code. | ACCEPTED | Add the duty to §2.7.2 and §3.1: when `turn_discarded` or `match_closed` is set, or §2.3.4's status check shows it, the client tells the person that the orders of the turn are gone or that the match was closed; this takes precedence over the text for the code. Amendment: a staff turn can fail inside the fallback policy, where no envelope answer reaches the client. Add to the duty: after every staff turn that ends in a failure, the client reads `getMatchStatus` and applies the check of §2.3.4 before it does anything else with the match. |
| REV-085 | 🟡 Major | Comprehension | **Hazard**: No duty tells the player that a load left out saved orders (§2.6.3, §3.1). | Add a duty to say that saved orders or records were dropped, and how many. | ACCEPTED | Add the duty to §2.6.3 and §3.1: after a load with dropped draft steps or records, or with `state_hash_matches` false, the client tells the person so, with the counts. |
| REV-086 | 🟡 Major | Implementation Readiness | **Hazard**: Recovery, single-instance and version-check rules are tested only on the Node wrapper, not on the web wrapper a person plays on (§4.2, §4.3.1, §4.3.3). | Extend the browser trial with a simulated mid-match exception and restore, a forced retirement and an `ABI_MISMATCH` rejection. | ACCEPTED | Extend the browser trial of §4.3.3 on the web wrapper: a simulated exception in the middle of a match followed by the restore of §2.9.4 with equal state hash, a forced fresh instance that retires the former one, and an `ABI_MISMATCH` rejection. |
| REV-087 | 🟡 Major | Implementation Readiness | **Hazard**: The recursive `pnpm` build and test will need the Rust and `wasm` tools on every machine, which the design does not say (§2.1, §3.1). | Record the effect in §2.1, in what the hand-off notes tell Machine 1 and in their manual check. | ACCEPTED | Record the effect in the §2.1 table and in the hand-off list of §3.1 (what Machine 1 is told), and include it in the manual check of the hand-off notes: from this cut on, `pnpm -r run build` and `pnpm -r run test` need the Rust toolchain, the `wasm32` target, `wasm-pack` and the pinned `wasm-bindgen-cli`. |
| REV-088 | 🟢 Nit | Boundary, Codebase Details, Hostile Critic | **Hazard**: A restore keeps the memory banks stored during the discarded turn, so the staff remembers a turn that was undone (§2.3.4, §2.6.1). | Trade-off: say the banks are kept, restore them from the boundary save, or have the client write them again. | ACCEPTED (MODIFIED) | Say in §2.3.4 that memory banks written during a discarded turn are kept, as `match_protocol` keeps only the latest copy; the staff may remember a turn that was undone, and the orchestrator writes its banks again when it replays the turn. The same holds for `discard_draft`. |
| REV-089 | 🟢 Nit | Boundary | **Hazard**: `importTurnBundle` does not say whether a bundle for a local side's turn is accepted (§2.2.9, §2.8). | State the rule: refuse it, or accept it and add a duty to ask the person to confirm. | ACCEPTED | State in §2.2.9: a bundle whose turn belongs to a local side is refused with `INVALID_REQUEST`; a local side's turns come from play or from a save. |
| REV-090 | 🟢 Nit | Boundary | **Hazard**: An `init_match` or `shutdown` request through a borrowed handle still replaces or closes the person's match (§2.2.1, §2.3.1). | Say the guarantee covers only `free()` and add a duty, or let a borrowed handle refuse both requests. | ACCEPTED (MODIFIED) | Through a `TransportHandle` the request `shutdown` is answered with `shutdown_ack` and closes nothing. `init_match` replaces the match as always; add the client duty that a client which starts matches itself does not let the orchestrator send it. |
| REV-091 | 🟢 Nit | Boundary | **Hazard**: INV-2 as worded cannot hold, since a local view rightly shows spotted enemy units, hex owners and other public data (§2.10). | Limit it to what is hidden and name the public data. | ACCEPTED | Reword INV-2 to what is hidden: nothing that the fog-of-war rules hide from a side reaches that side's caller; name the public data a view rightly carries (spotted enemy units, hex owners, and the other public facts the view type defines). |
| REV-092 | 🟢 Nit | Boundary | **Hazard**: `ARCHITECTURAL_DIVERGENCE`: the type-only, build-time dependency on `llm_orchestrator` is in neither `sdd_depends_on` nor the departures of §1.2. | Add one sentence in §1.2 or §2.9.3 that names the edge. | ACCEPTED | Name the edge in one sentence in §2.9.3 and list it among the departures of §1.2: the package uses the type declarations of `@open-hex/llm-orchestrator` at build and test time only; nothing of that package is in the shipped files. Amendment: correct the wording in §1.2 and §2.9.3: the package uses the orchestrator's type declarations at build time and its code in tests only; nothing of that package is in the shipped files. |
| REV-093 | 🟢 Nit | Zoom-Out | **Hazard**: No target covers the most frequent render read, the one right after an order (G-3, G-4). | Add a third measure to G-3 and set its limit from trial 3 of §4.3.4. | ACCEPTED | Add a third measure to G-3: the render read right after one applied order takes at most 30 ms and at most 100 KB. Mark it as a guess that trial 3 of §4.3.4 sets. Amendment: the read after one applied order does more work than the read in which the client holds every chunk, so its limit must not be the tighter one. Set the third measure of G-3 to at most 80 ms and at most 400 KB, still marked as a guess, and say that trial 3 of §4.3.4 sets the second and third measures together. |
| REV-094 | 🟢 Nit | Zoom-Out | **Hazard**: Promise-valued planner results serve a worker proxy that the orchestrator cannot use (§2.5.3). | Make `StandardAiPlanner` the two synchronous methods and keep only `currentPlanner` asynchronous. | ACCEPTED | `StandardAiPlanner` is the two synchronous methods; only `currentPlanner` may be asynchronous. Amendment (decided with REV-122): the ready policy is made with `createStandardAiFallbackPolicy({transportModule, trivialPolicy})`; the parameter `currentPlanner` is removed, and with it the rule that it makes no instance. The policy calls the two synchronous planner methods on the instance of the newest handle of its `TransportModule`. When that instance is dead or replaced, or the module has given out no handle yet, the policy calls no planner and returns the result of `trivialPolicy`. Update §2.5.3, the duties of §3.1 that mention `currentPlanner`, and the rows of §4 that name the policy. |
| REV-095 | 🟢 Nit | Zoom-Out | **Hazard**: The replay cache counters of `MemoryStatisticsDto` have no consumer and put an internal cache into the versioned contract (§2.7.1). | Drop `replay_cache` or name its consumer. | ACCEPTED | Drop `replay_cache` from `MemoryStatisticsDto`. |
| REV-096 | 🟢 Nit | Comprehension | **Hazard**: The state table does not say whether the two staff record writes work once the match has ended (§2.9.1). | Say so in both ended rows. | ACCEPTED | Say in both ended rows of §2.9.1 and in §2.2.11 that both writes stay available under the rules of `match_protocol`: a memory bank at any time; a staff dispatch for a closed turn, and also for the open turn while the match is ended but not sealed. Neither answers `MATCH_ENDED`. |
| REV-097 | 🟢 Nit | Comprehension | **Hazard**: `MatchStatusDto` does not say whose turn it is, so a loop of AI turns needs a second request after each one (§2.7.1). | Add the three turn fields, or say they are read with `get_state_summary`. | ACCEPTED | `MatchStatusDto` gets `turn`, `active_side_id`, `active_power` and `stage`, with the meaning they have in the state summary of the envelope. |
| REV-098 | 🟢 Nit | Comprehension | **Hazard**: A caller of `initWasm()` cannot tell whether it made the instance, and the owner of one made through the transport is unstated (§2.2.1, §2.9.4). | Keep the ownership rule and say who owns an instance the transport module made. | ACCEPTED | Say in §2.2.1: the client owns every instance of its JavaScript context, also one that the transport module made after a trap; the client gets it with `initWasm()` and frees it. |
| REV-099 | 🟢 Nit | Comprehension | **Hazard**: A `wasmLocation` passed while an instance exists has no stated effect on it (§2.2.1). | Say that it applies only to instances made from then on. | ACCEPTED | Say that `wasmLocation` applies only to instances made from then on. |
| REV-100 | 🟢 Nit | Codebase Details | **Hazard**: A pack with a figure above JavaScript's safe range would load and then make `getScenarioReference` fail (§2.2.2, §2.7.1). | State one behavior: clamp the figure, or refuse the pack in `loadScenario`. | ACCEPTED | `loadScenario` refuses such a pack, with the code the design uses for a pack that fails validation. |
| REV-101 | 🟢 Nit | Hostile Critic | **Hazard**: An engine fault while `loadMatch` replays the draft has no stated outcome (§2.6.3). | Say that the load fails, the old match stays untouched and `discard_draft` is the next step. | ACCEPTED | Say in §2.6.3: the load fails with the code the design uses for a draft that cannot be replayed, the match that was open before the call stays untouched, and a load with `discard_draft` is the next step. |
| REV-102 | 🟢 Nit | Hostile Critic | **Hazard**: A seal that keeps failing makes `saveMatch` fail for good, and no duty covers it (§2.3.2). | Add a duty to offer the last outside save. | ACCEPTED | Add the duty to §2.3.2 and §3.1: when the seal keeps failing, the client offers the person the last save it keeps outside the instance. |
| REV-103 | 🟢 Nit | Hostile Critic | **Hazard**: It is unstated whether a forced fresh request retires the healthy instance before the new one is verified (§2.2.1). | Retire only after the new instance passes, and keep the current one when creation fails. | ACCEPTED | The former instance is retired only after the new one has passed its checks; when creation fails, the current instance stays live and the call rejects. |
| REV-104 | 🟢 Nit | Hostile Critic | **Hazard**: What a forced call receives when it overlaps an ordinary creation is unstated (§2.2.1). | State it beside the rule that overlapping calls share one creation. | ACCEPTED | Say beside the rule on overlapping calls: calls are served in the order made; a forced call waits for a creation in flight and then makes its own instance. |

#### REV-071: Two parties can recover the same trap
* **Scope**: §2.2.1 (retiring, transport module), §2.7.2, §2.9.4, §3.1, G-10. Builds on REV-003 and REV-013 and reverses neither.
* **What's Wrong**: A typed call such as `getRenderData` traps. The client follows §2.9.4 and the person plays on. The orchestrator's handle stays on the dead instance, so its next request throws `InstanceDeadError`. The reviewers report that `recoverFromTrap` in `wasm_transport.ts` then calls `initWasm({ forceFreshInstance: true })`, which retires the client's restored instance, and `restoreSession` loads the last kept save. A whole turn can be lost without a second fault. G-10 tests only a trap that the transport meets itself. A related case: when the client forces a fresh instance while the old one is alive, the old handle throws `INSTANCE_FREED`, which the orchestrator does not retry, so that transport stays unusable.
* **How to Fix**: Trade-off between two options. (a) A client duty: whenever the client replaces the instance, it shuts down the transport and creates a new one before the next staff turn. This needs no new mechanism. (b) In the transport module: a forced request from a stale handle, made while a newer instance is alive, returns a handle on that instance without retiring it, and `restoreSession` does not reload an open match. Option (b) does not reach the `INSTANCE_FREED` case, which starts no recovery. Add a check beside G-10: a typed method traps, the client restores and plays on, then the transport sends a request, and nothing is lost.

#### REV-072: The save duty leaves the person's finished turn exposed
* **Scope**: §2.6.1, §2.9.4, §3.1. Related to REV-013, whose suggested fix also named a save before a run of AI turns.
* **What's Wrong**: The listed duty is a save at least at the start of every person's turn. A trap in the AI or staff turn that follows rewinds the person's whole finished turn.
* **How to Fix**: Add the duty. The accepted rule that everything since the last save is lost stays as it is.

#### REV-073: Late orders from a staff turn can reach another match
* **Scope**: §2.2.1, §2.2.5, §2.2.8, §2.3.1.
* **What's Wrong**: A staff turn spans many calls with long waits. A borrowed handle is tied to the instance and not to the match, and `apply_action`, `finish_stage2` and `end_turn` carry no match, turn or epoch identity. When a person loads a save during a wait, the late `end_turn` can close their open turn, and the hash chain records it as legitimate. Only the two planner methods check side, power and turn, and those can coincide.
* **How to Fix**: Trade-off. (a) The handle refuses changing calls with a typed error once another caller has replaced or closed the match, or closed its turn, until it is renewed. (b) State that the bridge gives no such protection, and add a duty to abort and await the staff turn and shut down its transport first. Either way, test a `loadMatch` between two requests of a staff turn.

#### REV-074: A stopped staff turn has no way forward
* **Scope**: §2.3.4, §2.5.3, §2.6.3, §3.1. Related to REV-008, which stays.
* **What's Wrong**: The reviewer reports that `failTurn` in `turn_memory.ts` poisons the transport for any failure after `beginStage2` except a recovered trap, so a transport can refuse a sound match after `turn_discarded`. It also reports that the strategic phase always starts with `beginStage2`, which only the start of a turn accepts. A retried staff turn, or a loaded draft from that point, then fails with `STAGE_VIOLATION` every time.
* **How to Fix**: After a failed staff turn, create a new transport over the same instance. At a clean boundary the staff turn may be tried again within the limit of §2.3.4. With the turn still open, finish it with `playStandardAiTurn`, or load with `discard_draft`. Test a staff turn stopped after `begin_stage2`, and a save and load at that point.

#### REV-075: A damaged draft is not detected
* **Scope**: §2.6.2, §2.6.3, `LoadMatchReportDto`, G-6.
* **What's Wrong**: `match_protocol` verifies the container, but the draft is checked only for `match_id` and `turn_seq`. A changed digit that still parses becomes another legal order and is applied and recorded. The reported `state_hash` has nothing to be compared with. The brief requires that accidental corruption of saves is detected.
* **How to Fix**: Add a SHA-256 over the draft bytes, with `SAVE_FORMAT_INVALID` on a mismatch. Keep the state hash at the save in the draft and report whether it was reached. This guards against accidents only and is not protection against tampering.

#### REV-076: A draft could close a turn
* **Scope**: §2.6.3 step 4.
* **What's Wrong**: The reviewer reports that the recorded step type has an `EndTurn` variant, and the design applies each draft step in order.
* **How to Fix**: State the refusal and test it.

#### REV-077: The replay cache budget has no bound and no consumer
* **Scope**: `OpenReplayRequestDto`, `openReplayFromMatch`, `openReplayFromSave`, INV-6.
* **What's Wrong**: Any `u32` is valid, which is the whole address space of the module, and the reviewer reports that `match_protocol` counts the budget in JSON bytes and not in real memory. No goal, client duty or planned screen sets it.
* **How to Fix**: The recommendations differ. The Hostile Critic keeps the field and sets a maximum. Zoom-Out fixes the budget at 64 MiB and drops the request type, or asks for a named consumer. Dropping it would also remove one case of REV-060.

#### REV-078: A large save can destroy the live match
* **Scope**: `loadMatch`, `openReplayFromSave`, §2.9.1.
* **What's Wrong**: The reviewer reports that `match_protocol` accepts save bodies up to 256 MiB uncompressed, almost five times the measured 54 MB. The new match or replay is built completely while the old one stays. `openReplayFromSave` is said not to touch the live match, yet it can destroy it.
* **How to Fix**: Set the limit and name the error a larger file gets.

#### REV-079: Peak memory has no figure
* **Scope**: G-8, §4.3.4 item 2. Related to REV-016, which stays.
* **What's Wrong**: G-8 judges memory only after short cycles of one AI round.
* **How to Fix**: Add a figure for a whole-game live match with an open replay and a `loadMatch`.

#### REV-080: INV-6 cannot cover memory exhaustion
* **Scope**: INV-6, §2.9.4, §3.1.
* **What's Wrong**: A failed allocation traps and destroys the live match, whatever the input.
* **How to Fix**: Reword INV-6 and add the advice to the client duties.

#### REV-081: The view epoch has two readings
* **Scope**: §2.4.1, §2.3.4, `MatchStatusDto.view_epoch`, `ReplayStatusDto.view_epoch`.
* **What's Wrong**: The epoch "starts at 1 in each instance" and rises with opened replays, which reads as one counter. The text then speaks of the epoch "of the source", which reads as one per slot. With one counter, opening a replay drops the live render cache and can make a client believe its turn was discarded. It is also unclear whether the first match has epoch 1 or 2.
* **How to Fix**: For example: one instance counter, a slot takes its next value when filled or restarted, and replay operations never change the live value.

#### REV-082: Unreadable standing orders have one rule for one method only
* **Scope**: §2.5.1 point 1, §2.5.2 request fields, `INVALID_REQUEST`.
* **What's Wrong**: The lenient rule contradicts the general rule on unknown fields without being named as an exception. If the planners follow the general rule, the ready policy gets a throw, holds the theaters and tells nobody why. If they follow the lenient rule, High Command orders are dropped silently.
* **How to Fix**: State one rule in §2.5 and type the field so that any leniency is visible.

#### REV-083: One type name for two shapes
* **Scope**: §2.2.1, §2.9.3.
* **What's Wrong**: An export under the wrong name loses the typed methods or promises methods that the handle lacks.
* **How to Fix**: For example, name the handle `WasmBridgeTransportHandle` and say that `WasmBridgeInstance` extends it.

#### REV-084: The player is not told that a turn was lost
* **Scope**: §2.3.4, §2.7.2, §3.1. Does not reopen REV-025, which covers the developer's `message`.
* **What's Wrong**: `turn_discarded` and `match_closed` are flags, and through the envelope they are inferred from `getMatchStatus()`. Text chosen by `ENGINE_ERROR` cannot say that this turn's orders are gone or that a save must be loaded.
* **How to Fix**: Add both duties. An example is enough, such as "Your orders for this turn were lost. The match is back at the start of the turn."

#### REV-085: The player is not told that a load dropped orders
* **Scope**: `LoadMatchReportDto`, §3.1.
* **What's Wrong**: A player can go on without knowing that `draft_steps_dropped` or `draft_records_dropped` was not zero.
* **How to Fix**: Add the duty.

#### REV-086: The web wrapper's safety rules are never checked
* **Scope**: §4.1 web wrapper row, INV-8, INV-9, INV-12, §4.3.1, §4.3.3.
* **What's Wrong**: The wrapper tests run on `dist/nodejs`. The web wrapper is a separate entry whose only tier is `probe`, and its browser row names one life-cycle check, `free()` then a fresh instance. The trial of §4.3.4 uses a scratch build and not the finished wrapper.
* **How to Fix**: Add the three outcomes to the browser row, with the restored state hash equal to the saved one. The simulated exception accepted in REV-014 is enough, so the package needs no trapping export.

#### REV-087: The workspace build gains required tools
* **Scope**: §2.1, §2.9.3, §3.1, §4.3.3.
* **What's Wrong**: `pnpm -r run build` now runs `wasm-pack`, so it needs the tools of §2.9.3 and a matching `wasm-bindgen-cli`, also on a machine that does not build this cut.
* **How to Fix**: Add a row to §2.1 and carry it into the hand-off notes.

#### REV-088: Staff memory outlives the discarded turn
* **Scope**: §2.3.4, §2.2.11, §2.6.1. Related to REV-010, whose suggested fix asked to say whether such a bank is kept.
* **What's Wrong**: The reviewers report that `recover_last_clean_turn` clears pending steps and unsealed dispatches but leaves `memory_envelopes`. The bank enters the next boundary save and can reach later prompts. One reviewer adds that older dispatches evicted from the window of 256 are not brought back.
* **How to Fix**: The recommendations differ: state that banks are kept; restore from the boundary save when one exists; or have the client or orchestrator write the boundary's banks again.

#### REV-089: Import of a local side's turn is undefined
* **Scope**: §2.2.9, §2.8. Related to REV-005, whose suggested fix asked the same.
* **What's Wrong**: A person who picks a wrong file at the start of their own turn could have that turn played and closed.
* **How to Fix**: State the rule. Accepting it may be wanted to rebuild a match from bundles.

#### REV-090: A borrowed handle can still end the match
* **Scope**: §2.2.1, §2.3.1.
* **What's Wrong**: `handleRequest` passes everything through, and `init_match` also makes all playable sides local. The orchestrator's `transport.shutdown()` does not send `shutdown` today.
* **How to Fix**: Either option in the table.

#### REV-091: INV-2 is too strict to test
* **Scope**: §2.10 INV-2. Related to REV-007, which stays.
* **What's Wrong**: Read literally, spotted enemy units, hex owners and the role topology of `get_state_summary` break it.
* **How to Fix**: Name hex owners, victory points, role topology and scenario reference data as public.

#### REV-092: A dependency edge is not declared
* **Scope**: Front matter, §1.2 item 3, §2.5.3, §2.9.3. The declarations of REV-002 stay.
* **What's Wrong**: Neither the brief's graph nor `sdd_depends_on` shows the edge to `llm_orchestrator`.
* **How to Fix**: Name it as a build-time and type-only edge outside the cut graph. The build order itself is REV-106.

#### REV-093: The common render read has no target
* **Scope**: G-3, G-4, §2.4.2.
* **What's Wrong**: G-3 measures nothing held and nothing changed. The read after one order also refreshes visibility over the whole map, and G-4 stops before the redraw. The choice about `FowDelta` in §3.3 then rests on the wrong cases.
* **How to Fix**: Measure time and JSON size after one ground move with the earlier chunks held.

#### REV-094: An asynchronous planner has no user
* **Scope**: §2.5.3, `StandardAiPlanner`.
* **What's Wrong**: §2.9.2 places the orchestrator in the instance's thread, so the proxy case adds a second contract to type and test.
* **How to Fix**: Delete the proxy sentence. The type can be widened later without breaking callers.

#### REV-095: Replay cache counters are unused
* **Scope**: `MemoryStatisticsDto.replay_cache`, §2.7.1.
* **What's Wrong**: G-8 needs only `linear_memory_pages`.
* **How to Fix**: Either option in the table. `boundary_save_bytes` is not affected.

#### REV-096: Staff writes after the end
* **Scope**: §2.9.1 rows "Ended, not sealed" and "Match ended".
* **What's Wrong**: Neither write lists `MATCH_ENDED`, and the reviewer reports that `match_protocol` accepts records after a sealed victory. The column names neither.
* **How to Fix**: State it in both rows.

#### REV-097: The live status omits the turn
* **Scope**: `MatchStatusDto`, §2.2.5.
* **What's Wrong**: `ReplayStatusDto` has `turn`, `active_side` and `active_power`, and the live status has none.
* **How to Fix**: Either option in the table.

#### REV-098: Ownership is not visible
* **Scope**: §2.2.1, §2.9.4. Keeps the rule of REV-003.
* **What's Wrong**: After the orchestrator's recovery the fresh instance was made through the transport, so by the current rule the client may not free it.
* **How to Fix**: Name the owner of such an instance.

#### REV-099: Location of the `.wasm` for an existing instance
* **Scope**: §2.2.1 `wasmLocation`.
* **What's Wrong**: A call that returns the current instance ignores or applies the location; the text does not say.
* **How to Fix**: One sentence.

#### REV-100: Large scenario figures
* **Scope**: `ScenarioReferenceDto` cost fields.
* **What's Wrong**: The reviewer reports that the validator checks only the sign, and found no upper check in `scenario_schema` or the scenario builder.
* **How to Fix**: Choose the behavior and test it.

#### REV-101: A fault during draft replay
* **Scope**: §2.6.3 steps 4 and 5, §2.3.4.
* **What's Wrong**: It is unclear whether the load fails or returns the boundary without the draft, and which match `turn_discarded` would describe.
* **How to Fix**: State it as in the table.

#### REV-102: A finished match that cannot be saved
* **Scope**: §2.3.2, §2.3.3, §2.6.2. Keeps REV-011 and REV-021.
* **What's Wrong**: `saveMatch` retries the seal first, and a key conflict fails on every retry. The reviewer rates this unlikely in this release.
* **How to Fix**: Add the duty.

#### REV-103: Order of creation and retirement
* **Scope**: §2.2.1.
* **What's Wrong**: If the former instance is retired first, a failed fetch destroys a healthy match.
* **How to Fix**: State the order.

#### REV-104: Overlapping forced calls
* **Scope**: §2.2.1.
* **What's Wrong**: "Calls that overlap share one creation" has no exception for `forceFreshInstance`.
* **How to Fix**: State what the forced call receives.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-105 | 🟢 Nit | Codebase Details | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The test dependencies for the hash check are not named (§2.1, §4.3.1, G-9). | Add `europe_atlantic_harness` and `wasm-bindgen-test` as development dependencies. | [DEFERRED_TO_IMPLEMENTATION] | The build names the development dependencies it needs. |
| REV-106 | 🟢 Nit | Codebase Details, Boundary | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The two packages name each other, so `pnpm` may not build the orchestrator first (§2.9.3, G-11). | Check the order from empty `dist/` folders and order the build explicitly if needed. | [DEFERRED_TO_IMPLEMENTATION] | The build checks the order from empty `dist/` folders and orders the build explicitly if needed. |
| REV-107 | 🟢 Nit | Codebase Details | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The files served to the browser trial omit the runtime import of `@open-hex/protocol-types` (§4.3.3). | Serve that package's output and map its name with an import map. | [DEFERRED_TO_IMPLEMENTATION] | The build serves what the page imports at run time. |
| REV-108 | 🟢 Nit | Implementation Readiness | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The workspace build has no stated behavior when a new tool is missing (§2.1). | Fail with a message naming the missing tool and version, and keep other packages buildable through a filter. | [DEFERRED_TO_IMPLEMENTATION] | The build script fails with a message that names the missing tool and version. |

#### REV-105: Test dependencies
* **Scope**: §2.1 dependency paragraph, §4.3.1.
* **What's Wrong**: The recorded hash and the embedded pack are in `europe_atlantic_harness::recorded`, and `wasm32` tests need `wasm-bindgen-test`. A copied hash would drift.
* **How to Fix**: Follow the attribute pattern of `crates/europe_atlantic_harness/tests/ai_hash_parity.rs`.

#### REV-106: Build order with a dependency cycle
* **Scope**: §2.5.3, §2.9.3, G-11.
* **What's Wrong**: The orchestrator already names the bridge as an optional peer. Neither reviewer could verify how `pnpm` orders the two.
* **How to Fix**: Check both the filtered command and `pnpm -r run build`.

#### REV-107: Trial page imports
* **Scope**: §2.2.1 version check, §4.3.3 safety boundary.
* **What's Wrong**: Without a bundler the page also needs `packages/protocol-types/dist/`.
* **How to Fix**: Add it to the served scratch copy.

#### REV-108: Missing tools
* **Scope**: §2.1, §2.9.3. The declaration of the effect itself is REV-087.
* **What's Wrong**: A failed build of unrelated packages would be the first sign.
* **How to Fix**: Check the tools at the start of the build script.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-109 | 🟡 Major | Conciseness | **Hazard**: The G-10 test procedure is written out twice and the two copies already differ (§1.3, §4.3.1). | Keep the pass criteria in G-10 and the mechanics in §4.3.1. | ACCEPTED | Keep the pass criteria in G-10 and the mechanics in §4.3.1; make the two agree with the recovery rule of REV-071. |
| REV-110 | 🟢 Nit | Conciseness | **Hazard**: The Node row restates the cycle counts of G-8 (§4.3.3). | Replace the sentence with one that names both measures. | ACCEPTED | Replace the sentence with one that names the measures of G-8. |
| REV-111 | 🟢 Nit | Conciseness | **Hazard**: What a dead, freed or retired instance throws is spelled out three times (§2.2.1, §2.2.2, §2.7.2). | Let §2.7.2 own the rule and refer to it from the other two. | ACCEPTED | §2.7.2 owns the rule; §2.2.1 and §2.2.2 refer to it. |
| REV-112 | 🟢 Nit | Conciseness | **Hazard**: The repeat rule of `planTheaterFallback` is stated in full twice (§2.2.7, §2.5.2). | Keep the warning that it changes the match in the row and refer to §2.5.2 for repeats. | ACCEPTED | Keep the warning that it changes the match in the row of §2.2.7 and refer to §2.5.2 for repeats. Amendment: complete the rule of §2.5.2 on when the kept theater results and the kept directive plan are dropped: when the turn is closed, restored or loaded, or when the match is replaced or closed. |
| REV-113 | 🟢 Nit | Conciseness | **Hazard**: The last paragraph of §2.5.3 repeats §2.1 and §2.9.3. | Delete it and move its run-time statement and citation to §2.9.3. | ACCEPTED | Delete it and move its run-time statement and citation to §2.9.3. |
| REV-114 | 🟢 Nit | Conciseness | **Hazard**: The five reasons against plain reuse of the host preview rules given just below (§2.3.1). | Fold the bullets into one sentence that keeps all five reasons. | ACCEPTED | Fold the bullets of §2.3.1 into one sentence that keeps the reasons that still hold after this iteration's changes. |
| REV-115 | 🟢 Nit | Conciseness | **Hazard**: The reason why render data is its own type appears twice (§1.2, §2.4.2). | Shorten the §2.4.2 sentence to a reference. | ACCEPTED | Shorten the §2.4.2 sentence to a reference to §1.2. |
| REV-116 | 🟢 Nit | Conciseness | **Hazard**: The `cargo tree` sentence of §2.9.3 repeats INV-13 and §4.3.1. | Delete it. | ACCEPTED | Delete it. |
| REV-117 | 🟢 Nit | Comprehension | **Hazard**: Several planner terms, such as theater, garrison action, High Command and step, are not defined (§1.4, §2.5.2). | Add short entries to §1.4, name the three planners and say once that directives are the standing orders. | ACCEPTED | Add short entries to §1.4 for theater, garrison action, High Command, step and standing orders; name the three planners once and say once that directives are the standing orders. |
| REV-118 | 🟢 Nit | Comprehension | **Hazard**: The sentence on `prior_standing_orders` in §2.5.3 reads as if the orchestrator sets that field. | Start it with what the policy sends in that field. | ACCEPTED | Start the sentence with what the policy sends in that field. |
| REV-119 | 🟢 Nit | Comprehension | **Hazard**: The Node row of §2.11 puts an end-of-life date in the "Used" column. | Move the date into a sentence under the table. | ACCEPTED | Move the date into a sentence under the table. |

#### REV-109: G-10 is written twice
* **Scope**: §1.3 row G-10, last paragraph of §4.3.1. Keeps what REV-001, REV-014 and REV-037 put there.
* **What's Wrong**: Only §4.3.1 says how `restoreSession` reaches the instance, and the long cell hides the pass criteria.
* **How to Fix**: State in the cell the outcomes only: a power turn with an unchanged orchestrator, recovery with the saved state hash, Standard AI orders after a failed model call, and records that read back equal.

#### REV-110: Cycle procedure repeated
* **Scope**: §4.3.3 row "The story of G-1 in Node".
* **What's Wrong**: The last sentence restates G-8.
* **How to Fix**: "It also runs both cycle measures of G-8 and prints the memory figure at each compared cycle."

#### REV-111: Throw rules repeated
* **Scope**: §2.2.1 "Retiring", §2.2.2 "Errors", §2.7.2.
* **What's Wrong**: Three copies can drift.
* **How to Fix**: Keep §2.2.2 in agreement with §2.7.2, as REV-020 requires.

#### REV-112: Repeat rule stated twice
* **Scope**: §2.2.7 row, §2.5.2. Keeps the warning of REV-022.
* **What's Wrong**: The row repeats the whole rule.
* **How to Fix**: "Idempotent per theater and power turn (§2.5.2)."

#### REV-113: Dependency paragraph
* **Scope**: §2.5.3.
* **What's Wrong**: The peer dependency, the types-only import and the build order are given elsewhere.
* **How to Fix**: Move "neither package needs the other at run time (RSK-090)" to §2.9.3.

#### REV-114: Host reuse bullets
* **Scope**: §2.3.1.
* **What's Wrong**: Most bullets reappear in the request table and §2.3.2.
* **How to Fix**: Keep the lost action count of the strategic stage among the reasons, since REV-054 relies on it.

#### REV-115: `RenderSlice` reason
* **Scope**: §2.4.2 after the `RenderDataDto` table.
* **What's Wrong**: §1.2 item 3 already gives it.
* **How to Fix**: "Its parts are the existing generated types (§1.2)."

#### REV-116: Code generator sentence
* **Scope**: §2.9.3 bullets.
* **What's Wrong**: The invariant and the command row already hold it.
* **How to Fix**: Delete the sentence.

#### REV-117: Undefined planner terms
* **Scope**: §1.4, §2.5.2. Related to REV-027, whose finding listed several of these terms while its recorded resolution defines only the stages and the Stage 2 view.
* **What's Wrong**: "Standing orders", "directives" and "directive plan" appear to mean one thing, and the three planners are never listed together.
* **How to Fix**: The planners are the strategic, directive and theater planners.

#### REV-118: Hard sentence in §2.5.3
* **Scope**: §2.5.3, paragraph on standing orders.
* **What's Wrong**: The subject of "passes" is easy to misread.
* **How to Fix**: "As `prior_standing_orders`, the policy sends the standing orders that the orchestrator gives it."

#### REV-119: Date in the wrong column
* **Scope**: §2.11 table. Keeps the record of REV-039.
* **What's Wrong**: "Used" holds versions elsewhere.
* **How to Fix**: Move the date.

### Clean Architectural Passes

* **Operability:** 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Macro feasibility (Zoom-Out):** The architecture is feasible and addresses §1. No external version is shut down, `wasm-pack` 0.15.2 is the latest, and no platform feature makes the cut redundant. By reading only, a host built per call over the recording engine looks possible.
* **Boundaries (Boundary):** No silent archetype downgrade, and the trusted-mods, trusted-peer and no-hardening ceilings of the brief are respected.
* **Codebase grounding (Codebase Details):** The upstream names and types it checked match the repository, and the `match_protocol`, `tactical_executor`, `standard_ai` and `fog_of_war` calls exist with usable signatures.
* **Comprehension:** The design defines no scheduled job, and no new departure from the brief was found in the parts read.
* **Resilience (Hostile Critic):** Replay moves keep revisions monotonic, an ordinary refused `end_turn` leaves the turn unchanged, the unchanged orchestrator stops on other engine errors, and unmeasured targets are labelled.
* **Readiness (Implementation Readiness):** No walking skeleton is required, every §4.1 row is unchecked and listed once, every G and INV identifier has a coverage row, the recorded hash of G-9 exists and `Eval Scope: None` is right.
* **Text economy (Conciseness):** No embedded implementation code and no sprawling defensive matrix; the method, DTO and error tables are boundary contracts that should stay.

## Iteration 3 Review Findings

### Executive Summary

* **Verdict:** PASSED. No reviewer raised a Blocker. There are 12 Major and 18 Nit rows, and the Major rows still need triage.
* **Rows:** 30, REV-120 to REV-149 (Table 1: 20, Table 2: 3, Table 3: 0, Table 4: 7).
* **Count:** 27 reviewer findings (10 Major, 17 Nit) became 30 rows, because bundled findings were split and repeated ones merged.
* **Found by two reviewers each:** the wrong epoch answer after a recovered trap (REV-121, Boundary and Hostile Critic) and the missing run of the real command line (REV-131, Zoom-Out and Implementation Readiness).
* **Main clusters in Table 1:**
  * What the client does, and tells the person, after a failed staff turn or a trap (REV-120 to REV-122, REV-124).
  * Play by e-mail and loading (REV-123, REV-125, REV-128, REV-129, REV-132, REV-133).
  * Staff records (REV-126, REV-127).
  * The command-line program (REV-130, REV-131, REV-134).
* **Earlier decisions:** No finding asks to reverse one, so Table 3 is empty. REV-122, REV-130, REV-133, REV-139, REV-145 and REV-146 show where an outcome or condition of an earlier decision does not hold.
* **Edit order:** REV-143 and REV-144 rewrite text that REV-120 to REV-122 also change, so decide those three first.
* **Earlier code:** Three rows rest on behavior of the existing TypeScript that reviewers read and did not run: the orchestrator can close a turn that was stopped or reported as failed (REV-120), its `correlation.turn_seq` holds the round (REV-126), and the command line's session replay records no stage changes (REV-131). None is shown to be a bug.
* **🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)**
* **Blindness note:** All seven reviewers got the read rule before they started. No report says that it opened a restricted file, and none states outright that it did not.
* **Not verified by the synthesizer:** Claims about existing code, external versions and dates are as the reviewers reported them.
* **Context:** The brief is too large to read in one pass, so the synthesizer read the ranges with the invariants, the non-goals, the `wasm_bridge` cut block and the cut notes. No `architecture_triage_log.md` exists beside it.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-120 | 🟡 Major | Hostile Critic, Boundary | **Hazard**: The duty to finish a staff turn stopped after `begin_stage2` can make the client play, pass or close the next power's turn, the person's included (§2.5.1, §3.1). | Decide from the state of the match whether anything is left to finish, and test an abort after the first committed action. | ACCEPTED | The client decides from the state of the match, not from the staff turn's report. Before a staff turn it notes the open turn's number and power from `getMatchStatus`. After a staff turn that failed or was stopped after `begin_stage2`, it reads `getMatchStatus` again: when the same turn of the same power is still open, the match has no victor and the instance generation is unchanged, it finishes that turn as stated; when that turn is closed already (the orchestrator can close a turn and still report a failure), the match has ended, or the match was rewound by a restore, nothing is left to finish and the client goes on from the state it reads. §4.3.1 adds two cases to the check of the stopped staff turn: an abort after the first committed action, and a failure reported after the turn's `end_turn`. |
| REV-121 | 🟡 Major | Boundary, Hostile Critic | **Hazard**: After the orchestrator recovers a trap, the epoch comparison can report that nothing was lost although the match was rewound (§2.3.4, §2.4.1). | Say that the comparison holds only within one instance, and treat a replaced instance as a discarded turn whose state is read anew. | ACCEPTED (MODIFIED) | Instances are numbered. `WasmBridgeInstance` gets the read-only property `generation`: 1 for the first instance of a JavaScript context and one more for each instance made after it. Say that `view_epoch` holds only within one instance, and that the check of §2.3.4 compares the pair of `generation` and `view_epoch`: a changed generation means that the match was restored from a save and everything since that save is gone, so the client reads the state anew and tells the person. |
| REV-122 | 🟡 Major | Hostile Critic | **Hazard**: When the client and the orchestrator notice one trap at overlapping times, the save is loaded twice and later work is lost, against G-10 (§2.2.1, §2.9.4). | Require one shared recovery per dead instance that does not wait for the staff turn in flight, and test it. | ACCEPTED (MODIFIED) | One restore per dead instance, keyed by the generation. The package exports `createSharedRestore(restoreMatch)`: it takes the client's function that loads the kept save into a given `WasmBridgeInstance` and returns a function without parameters; each call restores the current live instance unless that generation is restored already or is being restored, in which case the call gets that restore's result. The client uses the returned function in its own recovery path and inside the `restoreSession` callback it gives the orchestrator. The client's recovery does not wait for a staff turn in flight and needs no call on the orchestrator's transport: that turn's handle and its fallback policy are bound to the dead instance (REV-071, amendment 2), so the turn ends through the orchestrator's own recovery. The duty of REV-073 to stop a staff turn first stays for every planned replacement of the match (a start or a load that is not a recovery). State this in §2.9.4 and in the duties of §3.1, add the helper to §4.1, and add to §4.3.1 two checks: the client and the transport notice one trap at overlapping times and the save is loaded once; and the client alone meets a trap while a staff turn waits on a model, the theater model call then fails so that the fallback policy is asked, and neither the policy nor any request of that turn changes the restored match (equal state hash), after which the turn is run again and succeeds. Amendment (confirmation of the duty the previous batch wrote into §2.2.1 and §3.1): until a staff turn in flight has ended, the client runs nothing else over that turn's transport and takes no new handle from its transport module. Keep the text as written. |
| REV-123 | 🟡 Major | Hostile Critic | **Hazard**: A turn bundle can be sent before a save that holds its turn exists, so a trap or a failed save can split an e-mail match for good (§2.2.9, §2.9.4). | Require a kept save with the closed turn before its bundle is released, and a warning before a save older than a sent bundle is offered. | ACCEPTED | Two client duties in §2.2.9 and §3.1: before a turn bundle is released to the opponent, the client keeps a save outside the instance that holds the closed turn; before it offers a kept save that is older than a bundle already released, it warns the person that loading it splits the match from the opponent's. |
| REV-124 | 🟡 Major | Comprehension, Boundary | **Hazard**: A restore after a trap loses every order since the kept save, and no duty requires the client to tell the person (§2.7.2, §2.9.4, §3.1). | Extend the duty to inform the person to a restore after a trap, saying what was lost and where the match now stands. | ACCEPTED | Extend the duty to inform the person in §2.9.4 and §3.1 to a restore after a trap: the client says that everything since the kept save is lost and where the match now stands (turn and power). |
| REV-125 | 🟡 Major | Comprehension | **Hazard**: A load with `discard_draft` throws away the open turn's orders but reports no drops and a matching hash, so no notice is triggered (§2.6.3, §3.1). | Add a duty to tell the person that the saved open turn's orders are gone. | ACCEPTED | `LoadMatchReportDto` gets `draft_discarded: bool`, true when the file held a draft that was left out on request. Add the duty to §2.6.3 and §3.1: the client then tells the person that the saved open turn's orders are gone. |
| REV-126 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: The design does not say where a caller gets `sequence`, `turn_seq` and `campaign_turn` of a staff dispatch, and the orchestrator's `turn_seq` holds the round (§2.2.11, §2.7.1). | Either let the bridge assign the three fields, or state each one's source and how an orchestrator entry maps to the DTO. | ACCEPTED (MODIFIED) | The bridge assigns the three fields. `recordStaffDispatch` takes a request type without them (one more root DTO). The bridge sets `sequence` to one more than the last stored; `turn_seq` to the open turn when the power is the active one and its turn is not yet closed, and otherwise to that power's last closed turn (a power that has had no turn is refused with `INVALID_REQUEST`); and `campaign_turn` to the round of that turn. The orchestrator's `correlation.turn_seq` holds the round and is not used for `turn_seq`. The bridge cuts `summary_text` to the limit of `match_protocol` at a character boundary, so that a client need not know the limit. State in §2.7.1 how an orchestrator entry maps to the request: the side from the outcome's side, the provenance from the outcome's role telemetry record with the same correlation, the rest from the entry. The records that `getStaffRecords` returns carry the assigned fields. `match_protocol` needs no change for this. |
| REV-127 | 🟡 Major | Comprehension | **Hazard**: The duty list never tells the client to store the staff's dispatches and memory banks or to hand them back after a load (§2.2.11, §3.1). | Add the duty to §3.1 and say in §2.2.11 when the client writes and reads the records. | ACCEPTED | Say in §2.2.11 when the client writes and reads: after each staff turn it stores every dispatch of the outcome with `recordStaffDispatch` and every changed bank with `setMemoryEnvelope`; after a load or a restore it reads them with `getStaffRecords` and gives the banks to the orchestrator as the memory state of the next staff turn, since the orchestrator keeps no bank storage of its own. The prior theater plans of the orchestrator are in no save and start empty after a load or a restore. Correct the sentence of §2.3.4 that says the orchestrator writes its banks again: the client does. Add the whole as one duty in §3.1. |
| REV-128 | 🟡 Major | Comprehension | **Hazard**: The duty list omits the next step after a draft that fails to replay, so a recoverable save can look broken (§2.6.3, §3.1). | Add the duty to offer a load with `discard_draft`. | ACCEPTED | Add the duty to §3.1: when a load fails because the draft cannot be replayed, the client offers a load with `discard_draft` and says what that gives up. |
| REV-129 | 🟡 Major | Zoom-Out | **Hazard**: Play by e-mail shapes many rules but is in no goal and no named check, so the cut can pass while two players cannot exchange a turn (§1.3, §4.3). | Add a goal for two hosts that exchange turn bundles and reach one state hash, and name its check. | ACCEPTED | Add goal G-12: two hosts, each with one local side and the same `match_id`, play three rounds of the real scenario by exchanging turn bundles, each host playing its own powers with the Standard AI; after every exchange both report the same state hash (read with `get_state_summary`); a bundle of another match, or of a turn after the next one, is refused and changes nothing, and a bundle already applied is answered as already applied and changes nothing. Add its row to §4.2 (unit, Deterministic Assertion) and name its check in §4.3.1 as a native test with two bridge cores. |
| REV-130 | 🟡 Major | Zoom-Out, Comprehension | **Hazard**: The promise of "the same full game" on the command line is overstated, since the native program has no Standard AI opponent, save file or replay (§1.1, §2.3.5). | Say that the command line gets the full rules through the envelope and name what it lacks, in the design and in the brief's Cut 14 note. | ACCEPTED | Say in §1.1, §2.3.5 and §3.1 what is true: through `open-hex-match-host` the command line gets the full rules and the recorded match through the envelope; it has no Standard AI opponent, no save file of `match_protocol` and no replay session of `match_protocol`, which are typed methods of the package (the command line's own session replay is a different thing and stays). Add one row for these three to the Deferred Options of §3.3. The engineer has corrected the same sentence in the brief's note. |
| REV-131 | 🟡 Major | Zoom-Out, Implementation Readiness | **Hazard**: No check runs the real command-line program against `open-hex-match-host`, so its only stated use is unproven (§2.3.5, §4.3). | Add a check in which the unchanged program plays, resumes and replays a session with equal hashes. | ACCEPTED | Add a check to §4.3.1: the Node command-line program of `packages/llm-orchestrator`, in its mock mode and pointed at `open-hex-match-host` with `--engine-bin`, runs a short session, resumes it with its step command and replays it, with equal state hashes. Say that a fault this check finds in the command-line program is corrected there, as the other faults of earlier cuts are, and give the statements of §2.1 and §2.3.5 that `llm-orchestrator` is not changed this one exception. |
| REV-132 | 🟢 Nit | Boundary | **Hazard**: `LoadMatchRequestDto.local_sides` has no validity rule, so an empty, neutral or unknown side has no stated result (§2.6.3, §2.7.1). | Apply the `local_sides` rule of `StartMatchRequestDto`, with `INVALID_REQUEST`. | ACCEPTED | The `local_sides` rule of `StartMatchRequestDto` applies to `LoadMatchRequestDto` as well, with `INVALID_REQUEST`. |
| REV-133 | 🟢 Nit | Boundary | **Hazard**: A match saved under the default `match_id` can be loaded with one local side and become an e-mail match, which REV-034 meant to exclude (§2.2.5, §2.6.3). | Trade-off: refuse such a load, or say that the rule covers only `startMatch` and the hash chain is the remaining guard. | ACCEPTED | `loadMatch` refuses, with `INVALID_REQUEST`, a save whose `match_id` is the default one when the request names fewer local sides than the match has playable sides. Amendment: close the same door on the other side, so that no match can be started that its own saves cannot restore. `startMatch` refuses, with `INVALID_REQUEST`, an explicit `match_id` of the default form when not every playable side is local. Amendment 2: so that the rules of §2.2 have a named check (the refusal of a default-form `match_id` at start, the refusal of a local side's bundle, the staff dispatch fields the bridge assigns), the native test row of §4.3.1 covers every rule of §2.2 to §2.8 instead of §2.3 to §2.8. |
| REV-134 | 🟢 Nit | Boundary, Comprehension | **Hazard**: A client of `open-hex-match-host` has no `getMatchStatus()`, so it cannot make the discarded-turn check of §2.3.4 (§2.3.5). | Say that the typed methods are missing there and how such a client learns of a lost turn. | ACCEPTED (MODIFIED) | Say in §2.3.5 that the typed methods are not available through the program, and how its client learns of a discarded turn: the program writes one line to standard error when it had to discard a turn, and the client, after an `ENGINE_ERROR`, reads `get_state_summary` and compares stage and state hash with what it expects. |
| REV-135 | 🟢 Nit | Boundary | **Hazard**: INV-11 says no save holds a credential, but staff text written by a model is checked only by a pattern scan that misses other token forms (§2.10). | Word INV-11 as what holds, naming the scan of `match_protocol` and the orchestrator's scrubbing. | ACCEPTED | Invariant: The bridge takes no credential in any request and writes none; staff text passes the credential scan of `match_protocol` before it is stored and the orchestrator's scrubbing before it reaches the bridge (INV-11). |
| REV-136 | 🟢 Nit | Boundary | **Hazard**: `ARCHITECTURAL_DIVERGENCE`: the direct dependencies on `sim_core` and `fog_of_war` are in neither `sdd_depends_on` nor §1.2. | Add both to `sdd_depends_on`, or say that the front matter lists only the brief's edges. | ACCEPTED | Add one sentence to §2.1: the front matter lists the edges of the brief; the crate also uses types of `sim_core` and `fog_of_war` directly, which those edges already bring in. |
| REV-137 | 🟢 Nit | Comprehension | **Hazard**: §2.5.1 point 4 excludes the AI error "the match has ended", and no point says what that error does. | Say that it arises only before the first step, so the bridge throws `MATCH_ENDED` and changes nothing. | ACCEPTED | Checked in `crates/standard_ai`: the match-ended error is made in one place, on entry of `play_power_turn`, before any step. §2.5.1 says that the bridge then throws `MATCH_ENDED` and changes nothing. |
| REV-138 | 🟢 Nit | Codebase Details | **Hazard**: `end_turn` runs through `MatchSession::end_turn`, whose errors carry no fog-of-war code, so upstream codes cannot pass unchanged (§2.3.1, §2.7.2). | Say that the bridge itself answers `MATCH_ENDED` or `STAGE_VIOLATION`, and that any other refusal has `fow_error_code: null`. | ACCEPTED | Say in §2.3.1 and §2.7.2 that for `end_turn` the bridge itself answers `MATCH_ENDED` or `STAGE_VIOLATION`, and that any other refusal has `fow_error_code: null`. |
| REV-139 | 🟢 Nit | Hostile Critic | **Hazard**: The duty to save "before opening a large file" misses a small compressed file that decodes to a very large body (§2.9.4, §3.1). | Require an outside save before any save file is opened while the open match has unsaved state. | ACCEPTED | Word the duty in §2.9.4 and §3.1 without 'large': the client keeps a save outside the instance before it opens any save file while the open match has state that is in no kept save. |

#### REV-120: Finishing a stopped staff turn can act on another power's turn
* **Scope**: §2.5.1 (finishing a stopped staff turn, `StandardAiTurnRequestDto`), §3.1 duties, §4.3.1. Related to REV-074, which stays: a turn that is still open can be finished.
* **What's Wrong**: `playStandardAiTurn` and `end_turn` act on whichever power is active, and neither names the turn it is meant for. The Hostile Critic reports that the turn may no longer be open. An abort after the first committed action does not stop the orchestrator, which ends the turn and returns success (`stage2_strategic.ts`, `stage3_operational.ts`). A `getStateSummary` that fails after a successful `endTurn` reports failure (`turn_memory.ts`). After a recovered trap the match is the last kept save, where an earlier power may be active, as Boundary also found. A late or repeated worker message that calls `playStandardAiTurn` does the same harm.
* **How to Fix**: Before the staff turn the client keeps the instance, `view_epoch`, `turn_seq` and `active_power`, and it finishes the turn only if all four are unchanged and the match has not ended. `playStandardAiTurn` can also take the expected `turn_seq` and refuse a mismatch with `NOT_ACTIVE_TURN`. `end_turn` keeps its wire type, so the client's check must cover it. Extend §4.3.1 with an abort after the first committed action, and with a trap check whose save is at least one power turn older than the staff turn. Require that no other power's turn is touched.

#### REV-121: The epoch check fails across instances
* **Scope**: §2.3.4, §2.4.1, §2.7.2, §2.9.4.
* **What's Wrong**: §2.3.4 takes only a higher `view_epoch` as a sign that the open turn is gone, while §2.4.1 says an epoch means nothing in another instance. The Boundary reviewer reports that after `restoreSession` has loaded the save into a fresh instance, the staff turn fails with `WASM_RUNTIME_RECOVERED`, and the new epoch is usually equal to or lower than the held one. REV-009, REV-081 and REV-084 settled parts of this check and did not cover a changed instance.
* **How to Fix**: State the limit in §2.3.4 and add the case. When the instance was replaced since the turn began (that failure code, a run of `restoreSession`, or a held instance that is dead or retired), the match is the restored save. The client does not finish the failed turn and reads `turn_seq`, `active_power` and `stage` from `getMatchStatus()`. Boundary rates this Major and the Hostile Critic Nit.

#### REV-122: Overlapping recoveries load the save twice
* **Scope**: G-10, §2.2.1 (transport module, one owner of recovery, staff turn in flight), §2.9.4, §3.1, §4.3.1. Does not reverse REV-071: its stated outcome, no second recovery, is what fails.
* **What's Wrong**: The mechanism works only when the client has finished before the orchestrator's next request. The Hostile Critic reports that when `recoverFromTrap` is already waiting for `initWasm` while the client restores, it still calls `restoreSession`, which loads the scenario and save again. Two asynchronous loads can also interleave. Sharing one recovery can deadlock under the present rules: the client waits for the staff turn to end before it loads, and the staff turn waits for `restoreSession`.
* **How to Fix**: One recovery per dead instance, used by the client's own path and by `restoreSession`. The second caller joins it, or finds the match restored and returns its state summary without loading. State that this recovery does not wait for the staff turn in flight. Add the duty to §3.1 and a §4.3.1 check in which both sides notice one trap, with exactly one load and no deadlock.

#### REV-123: A bundle can leave before its turn is saved
* **Scope**: §2.2.9, §2.3.2 to §2.3.4, §2.9.4, §3.1. Keeps REV-072 and REV-089.
* **What's Wrong**: Nothing orders the save of a closed turn before `exportTurnBundle`. If the sender then loses the instance, or `saveMatch` fails, the turn cannot be brought back. A local side's bundle is refused on import. Playing the turn again gives other steps under the same key, which the opponent refuses with `IDEMPOTENCY_CONFLICT`. The opponent's reply no longer fits the sender's hash chain. The duties to offer an earlier save lead to the same split without a warning.
* **How to Fix**: Add a write-ahead duty to §2.9.4 and §3.1: no bundle is released until a save with that turn is kept outside the instance. When a client offers a save older than a bundle already sent, it tells the person that the e-mail match cannot continue from there.

#### REV-124: The person is not told what a trap took
* **Scope**: §2.7.2 "Messages", §2.9.4, §3.1. Related to REV-013 and REV-084, which stay.
* **What's Wrong**: A notice is required only for `turn_discarded`, `match_closed` and the status check of §2.3.4. A trap in the person's own turn loses every order of that turn, the client's text is chosen by `INSTANCE_DEAD`, and the epoch check cannot show the loss in a new instance.
* **How to Fix**: Add the case to §2.7.2 or §2.9.4 and to §3.1. An example is enough, such as "The game had to restart. Your orders from this turn are lost; you are back at the start of your turn in round 4."

#### REV-125: A load that discards the draft is silent
* **Scope**: §2.6.3, `LoadMatchReportDto`, §3.1. Related to REV-085, which stays.
* **What's Wrong**: With `discard_draft` the draft is not read, so both dropped counts are zero and `state_hash_matches` is `true`. This is the rescue path after a damaged draft, an engine fault during replay or `SIDE_NOT_LOCAL`.
* **How to Fix**: State the duty in §2.6.3 and §3.1. The person must learn that the saved turn's orders are gone and where the match now stands.

#### REV-126: Staff dispatch fields have no stated source
* **Scope**: §1.4, §2.2.11, §2.7.1 "Staff records", §3.1.
* **What's Wrong**: The reviewers report that `match_protocol` needs `sequence` to rise strictly across both sides, `campaign_turn` to equal the round, and for the open turn the active side and power. The orchestrator returns `StaffDispatchEntry` values with `redactedSummary` and no `sequence`, `turn_seq`, `campaign_turn` or `summary_text`. Its `correlation.turn_seq` is the round, which equals the turn number only in the first power turn. A wrong value gives `MATCH_PROTOCOL_ERROR` without naming the field.
* **How to Fix**: Trade-off. (a) Preferred by Comprehension: `recordStaffDispatch` takes a request without the three fields and the bridge assigns them, with an optional `turn_seq` for a turn already closed. (b) Give each field a line in §2.7.1, including how to find the next `sequence` after a load. Say that `turn_seq` is `MatchStatusDto.turn_seq + 1`, read while the turn is open, and never `correlation.turn_seq`. With either option, say how an entry maps to the DTO, or that `web_client` designs the mapping.

#### REV-127: No duty keeps the staff's memory
* **Scope**: §2.2.11, §3.1, the check of the hand-off notes in §4.3.3. Keeps REV-064.
* **What's Wrong**: Only the client can call `recordStaffDispatch`, `setMemoryEnvelope` and `getStaffRecords`, because the envelope has no such request and the orchestrator is unchanged. §2.2.11 says a loaded game would otherwise lose the staff's memory. The hand-off notes are checked against §3.1, so the omission carries into Cut 16.
* **How to Fix**: Add the duty: store dispatches and banks after each staff turn and before the next save, and give them back to the staff after a load or a restore.

#### REV-128: The way out of a failed draft is not a duty
* **Scope**: §2.6.3 step 4, §3.1.
* **What's Wrong**: §2.6.3 says the next step is a load with `discard_draft`. The duty list has no such entry, and a client that only shows its text for `SAVE_FORMAT_INVALID` stops there.
* **How to Fix**: Add it to §3.1 in a few words with the section reference. It pairs with the notice of REV-125.

#### REV-129: Play by e-mail is never shown to work
* **Scope**: §1.3, §2.2.9, §2.8, §4.2, §4.3.1, §4.3.3. The same kind of gap as REV-037.
* **What's Wrong**: The rules for sides that are not local, the required `match_id`, the conflicting turn key, the import exception and the epoch change on import exist mainly for two hosts. The word "bundle" does not occur in §4, and the broad row of §4.3.1 covers "§2.3 to §2.8", which leaves out §2.2.9.
* **How to Fix**: Extend G-1 or add a goal: two instances or processes, each with one local side, play several turns by bundles, reach the same hash, and answer no read for the other side before the end. Include a repeated import (`already_applied`), a bundle for a local side (refused) and a conflicting version of one turn (refused). Widen the range of the §4.3.1 row to "§2.2 to §2.8".

#### REV-130: "The same full game" is not what the command line gets
* **Scope**: §1.1, §2.3.5, §3.1, §3.3, and "Two command-line hosts" in the brief's Cut 14 notes. A wording correction; REV-065 and the program stay.
* **What's Wrong**: §1.2 says the envelope has no message for saves, turn bundles, replays or the Standard AI, and the program serves only the envelope. Zoom-Out reports that the command line passes no `fallbackPolicy`, so a power without a language model gets the trivial hold policy. The brief's note carries the same sentence as the design.
* **How to Fix**: Say that the command line plays by the full rules of `turn_engine` through the envelope, and that it has no Standard AI opponent, save file or replay session of `match_protocol`.

#### REV-131: The real command line is never run
* **Scope**: §2.3.5, §4.1 program row, §4.2, §4.3.1 or §4.3.3. Keeps REV-065.
* **What's Wrong**: The only check is a Rust test that plays a short script. The reviewers report that the command line rebuilds a session from `action` and `end_turn` entries only, with no entry for `begin_stage2` or `finish_stage2` (`cli_session.ts`), requires equal hashes at each checkpoint, and stops a host that takes over 30 s on a request. The command line's tests that one reviewer read use only the land-only host. Neither reviewer showed a failure.
* **How to Fix**: Point the unchanged command line at the program with `--engine-bin` on the real pack, play several power turns with one orchestrated turn in mock or fallback mode and one human action, resume, and pass `replay`. Zoom-Out puts the check in the offline plan of §4.3.1. Implementation Readiness puts it in §4.3.3, adds the tier `probe` and states the outcome as a goal. If replay parity does not hold, state that limit in §2.3.5.

#### REV-132: Loading does not check `local_sides`
* **Scope**: §2.6.3, §2.7.1.
* **What's Wrong**: The list feeds every local-side check, and only `startMatch` limits it.
* **How to Fix**: At least one side, each playable, none twice, else `INVALID_REQUEST`.

#### REV-133: Loading passes by the `match_id` rule
* **Scope**: §2.2.5, §2.6.3. Related to REV-034, which stays.
* **What's Wrong**: A match with all sides local gets `match-<seed>` and can then be loaded with one local side. The reviewer rates the impact small, because `match_protocol` also checks the previous chain hash and state hash of a bundle.
* **How to Fix**: Refuse a load with a side that is not local when the save holds the default identifier, or limit the claim in §2.2.5 to `startMatch`.

#### REV-134: An envelope-only client cannot check for a lost turn
* **Scope**: §2.3.4, §2.3.5 "Differences from the module". Related to REV-009, which stays.
* **What's Wrong**: §2.3.4 says a program does not learn of a lost turn from message text, and the envelope carries no view epoch. Boundary reports that the current command line stops on an engine error and rebuilds from its session file, so the gap concerns other consumers.
* **How to Fix**: The recommendations differ. Boundary: after an `ENGINE_ERROR` without a known refusal code, treat the turn as lost and rebuild the match, or compare `stage` and `state_hash` of `get_state_summary`. Comprehension: say that the check is for clients of an instance, and that an envelope-only client relies on the error message and the next answer.

#### REV-135: INV-11 promises more than the scan gives
* **Scope**: INV-11, §2.2.11.
* **What's Wrong**: The reviewer reports that the scanner of `match_protocol` matches a fixed list of key names, URL forms and key prefixes.
* **How to Fix**: Say that no method, option or DTO field is meant for a credential, that staff text is scanned and known forms are refused with `CREDENTIAL_REJECTED`, and that the orchestrator's scrubbing is the first defense. No further scanner is asked for. The check itself is REV-141.

#### REV-136: Two dependency edges are not declared
* **Scope**: Front matter, §1.2 item 3, §2.1.
* **What's Wrong**: §2.1 names both crates as direct dependencies for their types, while the front matter and the brief's cut block list five cuts without them. The graph stays acyclic.
* **How to Fix**: Either option in the table.

#### REV-137: One AI error has no stated result
* **Scope**: §2.5.1 points 4 and 5.
* **What's Wrong**: A reader may suspect a path on which the turn is neither ended nor sealed. The reviewer reports that the error arises only before the first step (`turn_player.rs`).
* **How to Fix**: Add that sentence to point 4.

#### REV-138: `end_turn` answers must be formed by the bridge
* **Scope**: §2.3.1 (`end_turn` row and "After the end"), §2.7.2.
* **What's Wrong**: The reviewer reports that `MatchSession::end_turn` returns `InvalidBoundary` both for the strategic stage and after a victory, and that the recording engine's own `end_turn` always refuses with `StageViolation`, so the shared host cannot supply these answers for this request.
* **How to Fix**: State in §2.3.1 that the bridge answers `MATCH_ENDED` or `STAGE_VIOLATION` itself, and that any other refusal is `ENGINE_ERROR` with `fow_error_code: null`. The way the bridge decides is REV-140.

#### REV-139: "A large file" is not a testable trigger
* **Scope**: §2.6.2, §2.9.4, §3.1. Keeps the limits of REV-078 and the duty of REV-080.
* **What's Wrong**: §2.6.2 relies on the outside save for bodies of up to 256 MiB, which the limit of 16 MiB on the file does not bound. A client that judges by file size skips the save when it is needed.
* **How to Fix**: Word the duty by the state of the open match, as in the table.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-140 | 🟢 Nit | Codebase Details | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` The error of `MatchSession::end_turn` does not tell a victory from the strategic stage (§2.3.1). | Test `victor()` and `stage()` before calling it. | [DEFERRED_TO_IMPLEMENTATION] | The build tests the victor and the stage before it calls the method. |
| REV-141 | 🟢 Nit | Boundary | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` No canary check for INV-11 is named (§4.3.1). | Add a canary-secret check over a clean-boundary save and over a save with a draft. | [DEFERRED_TO_IMPLEMENTATION] | The build's tests for INV-11 use a canary secret over a clean-boundary save and over a save with a draft. |
| REV-142 | 🟢 Nit | Implementation Readiness | **Hazard**: `[DEFERRED_TO_IMPLEMENTATION]` An old release build of `open-hex-stdio-host` would be picked by the command-line tests and fail on the old version (§4.3.1). | Build that host in the release profile before `pnpm -r run test`, or require that no old release binary is present. | [DEFERRED_TO_IMPLEMENTATION] | The build makes the hosts its tests start before it runs them. |

#### REV-140: Checks before closing a turn
* **Scope**: §2.3.1 `end_turn`. The contract half is REV-138.
* **What's Wrong**: The two cases return the same error.
* **How to Fix**: As in the table.

#### REV-141: Canary check for credentials
* **Scope**: INV-11, §4.3.1. The wording half is REV-135.
* **What's Wrong**: §4.2 gives INV-11 the tier `unit`, and no check in §4.3.1 names it.
* **How to Fix**: Place a sentinel secret in staff text and assert that no save holds it.

#### REV-142: Stale stdio host in the test run
* **Scope**: §4.3.1 last row, §2.1 row `PROTOCOL_ABI_VERSION`.
* **What's Wrong**: The reviewer reports that the orchestrator's tests prefer `target/release` over `target/debug`, while the earlier `cargo test` refreshes only the debug binary. The failure with `ABI_VERSION_MISMATCH` would look like a fault of this cut. A checkout without an old release binary is not affected.
* **How to Fix**: Either option in the table.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-143 | 🟢 Nit | Conciseness | **Hazard**: Trap recovery is told both in the "One owner of recovery" bullet and in §2.9.4 (§2.2.1). | Cut the bullet to one sentence that points to §2.9.4. | ACCEPTED | Cut the bullet of §2.2.1 to what only it states and a reference to §2.9.4, as the texts stand after batch `wb-it3-b1s`. |
| REV-144 | 🟢 Nit | Conciseness | **Hazard**: The two paragraphs on a failed staff turn overlap and mix two conditions (§2.5.1). | Replace them with a table of three cases, after REV-120 is decided. | ACCEPTED | Replace them in §2.5.1 with one table of the cases as they stand after REV-120 (what the client reads, what it finds, what it does), and keep §3.1's duty in step. |
| REV-145 | 🟢 Nit | Conciseness | **Hazard**: The "Transport module" bullet still spells out errors that §2.7.2 owns, against REV-111 (§2.2.1). | Refer to §2.7.2 instead. | ACCEPTED | Refer to §2.7.2 instead. |
| REV-146 | 🟢 Nit | Conciseness | **Hazard**: The stdio-host row of §3.3 restates §3.1 instead of referring to it, against REV-065. | Make the reason "See §3.1, The older host stays." | ACCEPTED | Make the row's reason a reference to §3.1. |
| REV-147 | 🟢 Nit | Conciseness | **Hazard**: Seven small facts are stated twice (§2.3.1, §2.5, §2.6.3, §2.7.2, §2.9.4, §4.3.4). | Delete or shorten the second statement of each. | ACCEPTED | Delete or shorten the second statement of each fact the finding lists, where it still stands twice after this iteration's other changes. |
| REV-148 | 🟢 Nit | Conciseness | **Hazard**: Seven departures from the brief run on as one paragraph (§1.2). | Put them in a table of three columns, one row each. | ACCEPTED | Put the departures of §1.2 into a table of three columns, one row each. |
| REV-149 | 🟢 Nit | Zoom-Out | **Hazard**: §2.11 says the Node 22 end-of-life date was not fetched, and a reviewer has now fetched it. | State 30 April 2027 with its source, https://endoflife.date/nodejs, in place of the caveat. | ACCEPTED | State 30 April 2027 with its source, https://endoflife.date/nodejs, in place of the caveat. |

#### REV-143: Recovery told twice
* **Scope**: §2.2.1 bullet "One owner of recovery", §2.9.4. The single owner of REV-071 stays stated.
* **What's Wrong**: Both say who restores, that `restoreSession` loads when the orchestrator notices the trap first, and that no second recovery follows.
* **How to Fix**: "One owner of recovery: the client (§2.9.4), whether its own call or the orchestrator's meets the trap."

#### REV-144: Failed staff turn rules overlap
* **Scope**: §2.5.1, the two paragraphs after "After the call". Keeps every rule of REV-074 unless REV-120 changes one.
* **What's Wrong**: Both say how to finish a turn stopped after `begin_stage2`, and the second mixes the stage reached with the state of the transport.
* **How to Fix**: Rows for "before `begin_stage2`: may run it again", "after `begin_stage2`: finishes the turn or replaces the match" and "transport poisoned at any stage: also makes a new transport". Below the table, keep how to finish and when the orchestrator poisons its transport.

#### REV-145: Handle errors restated
* **Scope**: §2.2.1 bullet "Transport module".
* **What's Wrong**: It names `InstanceDeadError` and `INSTANCE_FREED` for a handle, which §2.7.2 also states.
* **How to Fix**: "While there is none, a call makes none and throws (§2.7.2)", and end the detach sentence with a reference to §2.7.2.

#### REV-146: Stdio host reason copied
* **Scope**: §3.1, §3.3.
* **What's Wrong**: The row repeats "The older host stays" almost word for word.
* **How to Fix**: As in the table.

#### REV-147: Seven small repeats
* **Scope**: §2.3.1, §2.5.1, §2.5.2, §2.6.3, §2.7.2, §2.9.4, §4.3.4.
* **What's Wrong**: (1) §2.3.1 "Only the points below are particular to the bridge". (2) §4.3.4 item 5, its last sentence. (3) §2.7.2 gives the reason for the `RuntimeError` base class twice. (4) §2.9.4 "Each of these costs a full save". (5) §2.6.3 step 1 restates the size rule. (6) §2.5.2 lists the fields of `planner_error` again. (7) §2.5.1 point 1 "read as the rule for all three methods above says".
* **How to Fix**: Delete (1), (2) and (4). Keep (3) under "Traps" with the note about the next request. For (5) write "after the size check of §2.6.2", for (6) drop the field list, and for (7) write "(§2.5)".

#### REV-148: Departures in one paragraph
* **Scope**: §1.2 item 3. Keeps all that REV-032 and REV-092 require.
* **What's Wrong**: A reader who checks one departure has to read them all.
* **How to Fix**: Columns "brief says", "this design does" and "reason".

#### REV-149: Node end-of-life date
* **Scope**: §2.11. Keeps REV-039 and REV-119.
* **What's Wrong**: The caveat is no longer needed. The reviewer reports that Node 22 ends on 30 April 2027.
* **How to Fix**: As in the table.

### Clean Architectural Passes

* **Operability:** 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* **Macro feasibility (Zoom-Out):** The architecture addresses the problem of §1. No version used is shut down or yanked, `wasm-pack` 0.15.2 is the latest, and no platform feature makes the cut redundant.
* **Boundaries (Boundary):** No silent archetype downgrade, and no defect in the parts of `match_protocol`, `tactical_executor` and `llm-orchestrator` checked against the design.
* **Codebase grounding (Codebase Details):** The paths, signatures, DTO fields and upstream behavior checked match the repository. The check was static and nothing was built.
* **Comprehension:** No job runs unattended, and each exit code of `open-hex-match-host` has one stated meaning.
* **Resilience (Hostile Critic):** A failed seal and its retries are sound, an engine fault inside a staff turn does not carry on against the restored boundary, and unmeasured figures are marked.
* **Readiness (Implementation Readiness):** Every §4.1 row is unchecked and listed once, every G and INV identifier has a tier and a grading policy, `Eval Scope: None` is justified and no walking skeleton is required.
* **Text economy (Conciseness):** No Blocker or Major, no embedded implementation code and no sprawling matrix of routine error cases.
