---
sdd_spec_id: SPEC-ai_gym
sdd_review_verdict: PASSED
sdd_iteration: 2
review_dispatch: "batch (grouped results); peak 4/4; eligible 7; delivery"
sdd_timestamp: '2027-01-01'
responsive_agents:
  - sdd-egm-gr-zoom-out
  - sdd-egm-gr-comprehension
  - sdd-egm-gr-boundary
  - sdd-egm-gr-codebase-details
  - sdd-egm-gr-hostile-critic
  - sdd-egm-gr-implementation-readiness
  - sdd-egm-gr-conciseness
dropped_agents: []
---

# Goldfish Review Swarm Report: Referee, Seats, History Scoring and Tournaments (`ai_gym`)

## Executive Summary

The verdict is **BLOCKED**. Four blockers stand, all in what the game record holds and when it is sampled (REV-001 to REV-004).

Triage of iteration 1 is closed: all 59 findings have a disposition (49 accepted, 4 accepted as modified, 4 deferred to implementation, 2 rejected), the four blockers accepted among them. The verdict above is the swarm's for the design as reviewed; only a new review iteration changes it.

| Table | Blocker | Major | Nit |
| :--- | :---: | :---: | :---: |
| 1. Macro architecture | 4 | 35 | 7 |
| 2. Implementation deferrals | 0 | 0 | 4 |
| 3. Relitigation | 0 | 2 | 0 |
| 4. Formatting and mechanical quality | 0 | 0 | 7 |

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module). The other seven lenses all replied, with no retries.
* `architecture_brief.md` changed while the review ran (281.6 KB at the first read, 290.6 KB later). It now has an `ai_gym` cut entry, graph edges, a workspace row and notes. Zoom-Out, Comprehension, Boundary and Codebase Details reported the brief as not naming the cut. That is out of date (REV-051).
* `design.md` was unchanged at a re-read after the last reviewer replied.
* The payload file lists `architecture_triage_log.md`, which does not exist.
* The synthesizer read brief lines 1 to 204 and 560 to 643. Most of the Section 4 triage table was not read, so relitigation routing was not checked against it.

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-001 | 🔴 Blocker | Comprehension, Codebase Details | **Hazard**: The record lacks starting hex holders and starting victory points, so several milestone kinds cannot be scored (§2.3.1, §2.4). | Record the starting holders and totals, limit or widen the hexes a milestone may name, and say when a round is read. | ACCEPTED | Header holds every victory hex with its starting holder and both starting totals; milestones may name only victory hexes; round N is read after the last `end_turn` of round N. Invariant: every milestone kind can be decided from the record alone. |
| REV-002 | 🔴 Blocker | Comprehension, Codebase Details, Hostile Critic, Boundary, Zoom-Out, Readiness | **Hazard**: The lost-with-idle-unit event cannot be computed as defined and one of its branches can almost never be true (§2.3.1). | Define "idle" from what the referee sees, fix the moment it is checked, and test that a known idle defender fails the check. | ACCEPTED (MODIFIED) | Referee counts `rear_idle_ground_units` before `end_turn`; `lost_undefended` events and `victory_hexes_lost_undefended_with_rear_idle_units` replace the idle-unit event and measure; two tests added; C-5 to be amended. Invariant: every figure a competence check reads is defined from what the referee sees. Follow-up: `lost_undefended` counts only a victory hex that changed side during the seat's applied steps, so a hex handed over in `end_turn` is a control change only. Follow-up: a ground unit carried at sea is never rear-idle and still counts among the ground units the power controls. |
| REV-003 | 🔴 Blocker | Codebase Details, Readiness | **Hazard**: Unspent capacity is read before the engine pays the production queue, so a power that spends normally looks wasteful (§2.3.1). | Read available capacity before the strategic stage and unspent capacity after the referee's `end_turn`. | ACCEPTED | Available capacity read before the strategic stage, unspent after the referee's `end_turn`; a turn that ends the game with no `end_turn` is left out; test added. |
| REV-004 | 🔴 Blocker | Codebase Details, Readiness | **Hazard**: The record is filled before `end_turn` and not after, so a capitulation or victory decided there is lost or recorded late (§2.2.2). | Read the world again after `end_turn`, including the one that ends the game, and credit it to the finished round. | ACCEPTED | Three reads per power turn, the last after `end_turn` also when it ends the game, credited to the finished round; two tests added. Invariant: the record holds every capitulation, control change and the final totals, each in its round. |
| REV-005 | 🟡 Major | Boundary, Zoom-Out, Hostile Critic, Readiness | **Hazard**: Pass or fail figures such as land contact and units without orders come from the AI being judged, against INV-3 (§2.3). | Have the referee derive every graded figure itself, and keep the seat's figures as diagnostics that no check reads. | ACCEPTED | Land contact (reach key `land_contact_reach`, default 6) and rear-idle units are referee figures; seat figures are kept as `seat_diagnostics`; INV-3 reworded; G-12 and C-4 to be amended. Invariant: no milestone or competence check reads a figure supplied by a seat. Follow-up: the record header holds the `land_contact_reach` and `support_wing_min_ground_attack` used in play, and `score` and `check_competence` refuse a record whose values differ from the milestone file's. |
| REV-006 | 🟡 Major | Hostile Critic, Readiness | **Hazard**: The units-without-orders count includes air wings and naval missions but is divided by ground units only (§2.3.2). | Count ground units only on both sides of the ratio. | ACCEPTED | Measure is `rear_idle_ground_percent`, referee-counted ground units on both sides; threshold key `max_rear_idle_ground_percent`. |
| REV-007 | 🟡 Major | Zoom-Out, Comprehension, Codebase Details, Hostile Critic | **Hazard**: Strength losses have two conflicting sources, and neither is safe as described (§2.3.1). | Choose one source, and show in the record when combat reports were cut off. | ACCEPTED | One source: ground-unit strength in the referee's world before and after each applied action; decreases only; `end_turn` changes not counted; combat reports not used. |
| REV-008 | 🟡 Major | Readiness, Comprehension, Hostile Critic | **Hazard**: The ten-round loss share has no stated base and no rule for games under ten rounds (§2.3.2). | State what the share is a share of and what a short game reports. | ACCEPTED | Base is the ground strength at the start of the window's first round; largest share over all windows; fewer than 10 rounds is one window; a zero base is skipped. |
| REV-009 | 🟡 Major | Comprehension | **Hazard**: Supported attacks count shore bombardment here but only close air support in the Standard AI's check C-3 (§2.3.2). | Count close air support only, or amend C-3. | ACCEPTED | Close air support only; `ground_attacks` and `supported_ground_attacks` defined on applied `AttackHex` actions. |
| REV-010 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: "Bombers may fly" and the tactical bomber class are undefined, and the AI's own classifier is private (§2.3.1). | Define both in this design. | ACCEPTED (MODIFIED) | `tactical_bombers` and `bombers_may_fly` removed; referee figure `ground_attack_air_wings` (wing types with ground attack above zero) selects the power turns of `supported_attack_percent`; weather is absorbed by the threshold. Follow-up: `ground_attack_air_wings` counts wing types with ground attack of at least `support_wing_min_ground_attack` (default 1), and C-3 joins the checks to be reworded. Follow-up: the record header holds that value and `land_contact_reach`, and a record whose values differ from the milestone file's is refused, not reinterpreted. |
| REV-011 | 🟡 Major | Comprehension | **Hazard**: Thresholds are not mapped to checks, and check names, `applies` and the result for an absent measure are unstated (§2.2.3, §2.4). | Add one table giving each check's name, measure, threshold, precondition, pass rule and absent-value result. | ACCEPTED | Check table added to §2.3.2; an unmet precondition, absent key or absent measure gives `applies: false`. |
| REV-012 | 🟡 Major | Zoom-Out, Readiness | **Hazard**: One kind per milestone cannot express H-4, H-6 or H-10, and splitting them changes the score (§2.4). | Let a milestone hold several conditions that must all be met. | ACCEPTED | A milestone holds a list of conditions, met only when all are; the note reports the first that failed. |
| REV-013 | 🟡 Major | Boundary, Zoom-Out, Hostile Critic, Comprehension, Readiness | **Hazard**: Nothing detects seats or a referee built on different rule crates, which §1.2 item 4 says the gym solves (INV-5). | Embed a baseline identity in every build, report and record it, and refuse a mismatch before the first turn. | ACCEPTED (MODIFIED) | Identity file beside each built seat, commits in the record header, state hashes compared after `ready` and every power turn; nothing compiled in; §1.2 item 4 and INV-5 reworded. Invariant: a built seat on another baseline is refused before the first turn; other rule differences end the game as invalid at the first differing hash. |
| REV-014 | 🟡 Major | Boundary, Hostile Critic | **Hazard**: A candidate AI can read the enemy's view from its full replica and win without any fault (INV-4). | Give the AI a restricted engine that faults forbidden calls, or narrow INV-4 to what the referee sends. | ACCEPTED | Both seat kinds hand the AI a restricted engine; fault `ForbiddenQuery` and a test added. Invariant: the AI in a seat can read only the view of the side it plays. |
| REV-015 | 🟡 Major | Boundary, Comprehension, Codebase Details | **Hazard**: The seat protocol relies on `PowerTurnReport` and error codes that the Standard AI does not promise to keep stable (§2.5, §2.7). | Define a gym-owned wire form for the fields used, or have the Standard AI's design freeze these types. | ACCEPTED | The protocol owns its wire form: a `diagnostics` object with optional fields and a free-text `code`; §2.7 lists what the gym needs of `standard_ai`, read by one adapter. |
| REV-016 | 🟡 Major | Boundary, Zoom-Out, Comprehension, Codebase Details, Hostile Critic, Readiness | **Hazard**: `git worktree` writes into the repository's own `.git`, contradicting G-7 and INV-6, and the planned test would not notice (§2.6). | Export or clone into the work directory without registering anything, and extend the test. | ACCEPTED | Builder exports with `git archive` into the work directory; test extended to `.git` worktrees, refs and stash. Invariant: building a seat runs no git command that writes to the repository. |
| REV-017 | 🟡 Major | Boundary, Codebase Details, Readiness | **Hazard**: The referee must call `TurnEngine::world()`, which the `turn_engine` design reserves for `match_protocol` and tests (ARCHITECTURAL_DIVERGENCE). | Name the call and record the gym referee as an allowed native-only caller in the `turn_engine` design. | ACCEPTED | §2.1 names `TurnEngine::world()` and `victory_points()`; §3.1 hand-off notes report the change the `turn_engine` design needs, which this cut does not edit. |
| REV-018 | 🟡 Major | Boundary, Comprehension, Hostile Critic | **Hazard**: Entry names become record file names, so slashes or absolute paths break or escape the record directory and duplicates overwrite (§2.2.4). | Restrict names, derive safe defaults, refuse duplicates and state the overwrite rule. | ACCEPTED | Name pattern `[A-Za-z0-9._-]{1,64}`, safe default names, duplicates refused, existing record files overwritten and their place printed. |
| REV-019 | 🟡 Major | Boundary | **Hazard**: The design does not say that a candidate's author must be trusted, although building and playing it runs its code as the user (§2.11). | State that naming a revision approves running it and that sandboxing is out of scope. | ACCEPTED | §2.11 states that naming an entry approves running its code, that seats are not sandboxed and that untrusted branches must be read first. |
| REV-020 | 🟡 Major | Boundary, Hostile Critic | **Hazard**: The builder copies the whole `crates/standard_ai`, including its manifest and any build script, against a fixed lock file (§2.6). | Overlay only the source directory, build with a locked lock file and report other changed paths. | ACCEPTED | Only `crates/standard_ai/src` is laid over the baseline; `--release --locked`; other changed paths listed and warned. Invariant: a seat differs from the baseline only in the content of that directory. |
| REV-021 | 🟡 Major | Comprehension, Codebase Details, Readiness | **Hazard**: `Entry`, several other types and the seat builder's operation and repository have no defined contract (§2.2, §2.6). | Define the types and one builder operation taking repository, work directory and revision. | ACCEPTED | `Entry`, `EntrySource`, `BuiltSeat`, `build_seat`, `Expectations`, `CompetenceThresholds` and `MilestoneTally` defined; `--repository` added; `build_seat` added to §4.1. |
| REV-022 | 🟡 Major | Comprehension | **Hazard**: An unbuildable entry is both a `SeatBuild` error and an entry that merely takes no part (§2.6, §2.8). | Say which applies and where an excluded entry appears in the result. | ACCEPTED | `build` fails with `SeatBuild`; `play` and `tournament` leave the entry out, list it under `excluded` and exit 1. |
| REV-023 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: Loading milestones and re-scoring records lack the scenario, a record loader, an error code and a mismatch rule (§2.2.3, §2.2.5). | Pass the scenario in, add `--scenario` to `score`, and define record loading and its failures. | ACCEPTED | `load_expectations` takes the scenario; `load_record` and `RecordLoad` added; `score --scenario` refuses a record of another scenario. |
| REV-024 | 🟡 Major | Comprehension, Readiness, Codebase Details, Conciseness | **Hazard**: Fault kinds and outcomes do not match, notably wrong hash against `Diverged`, observe failure and version mismatch (§2.2, §2.5). | Add one table from each fault to its kind and recorded outcome. | ACCEPTED | One fault table in §2.2.2; every fault gives `Forfeit`; the separate outcome `Diverged` removed. |
| REV-025 | 🟡 Major | Readiness, Hostile Critic, Comprehension | **Hazard**: A game ending in `EngineFailure` leaves its pairing valid and matches no exit code (§2.2.4, §2.2.5). | Treat every outcome other than victory or round limit as invalid and non-zero. | ACCEPTED | A game is complete on victory or round limit only; any other outcome invalidates the pairing and exits 1. Invariant: only complete games count toward a valid pairing. |
| REV-026 | 🟡 Major | Hostile Critic | **Hazard**: A seat that leaves the strategic stage open causes an engine failure that no fault kind blames on it (§2.2.2). | Fault a turn that cannot be ended and has no victor. | ACCEPTED | A refused `end_turn` with no victor faults the playing seat with `UnfinishedTurn`. |
| REV-027 | 🟡 Major | Hostile Critic, Codebase Details, Comprehension | **Hazard**: A victory inside the strategic stage leaves victory-point totals and the last message to seats undefined (§2.2.2). | Keep the last readable totals and say what the seats are told. | ACCEPTED | After a victory inside the seat's steps: no further step applied, last readable totals kept, events recorded, both seats sent `stop`. |
| REV-028 | 🟡 Major | Hostile Critic, Conciseness | **Hazard**: Engine faults are recorded as the AI's fault and the steps that would show the cause are thrown away (§2.5). | Keep the code and steps in the record and separate engine faults from AI faults. | ACCEPTED (MODIFIED) | `code`, `message` and `steps` kept in the record's fault; still that seat's forfeit; the code tells engine from AI fault; the table counts forfeits by kind and code. |
| REV-029 | 🟡 Major | Hostile Critic, Comprehension | **Hazard**: The time limit covers only a reply, so a seat that stops reading or a full error pipe can hang the run (§2.5). | Put one deadline on each whole exchange, drain standard error and kill on expiry. | ACCEPTED | One deadline per whole exchange, standard error read continuously, process killed on expiry with `Timeout`. Invariant: no seat can make a game wait longer than the time limit per exchange. Follow-up: the invariant is reworded to cover process seats only, since the in-process seat runs inside the referee and has no time limit. |
| REV-030 | 🟡 Major | Hostile Critic | **Hazard**: One failed seat start, worker panic or record write discards every finished game (§2.2.4). | Make these per-game outcomes, save each record as its game ends and always return the table. | ACCEPTED | `Start` and `EngineFailure` are per-game outcomes; records written as games end; unwritten records reported; `WorkerFailed` removed. Invariant: a tournament always returns the table of the games played. |
| REV-031 | 🟡 Major | Hostile Critic | **Hazard**: A partial, concurrent or redirected build can leave the wrong program in the seat cache (§2.6). | Build under a lock with an explicit target directory, publish by rename and check identity before reuse. | ACCEPTED | Builds run one at a time under a lock, with the target directory set inside the work directory; program and identity file move into place by rename; a seat is reused only when its identity file names the same commits. Follow-up: `standard_ai` and everything that depends on it are compiled afresh for every seat build, and the builder test builds an older entry after a newer one and expects different `AI_VERSION` numbers. Follow-up: each baseline commit has its own build directory and target directory under the work directory, so compiled output is never shared between baseline commits (within one baseline `standard_ai` and its dependents are still compiled afresh for every seat build), which narrows the one shared build directory of REV-050 to one per baseline. |
| REV-032 | 🟡 Major | Comprehension, Readiness, Hostile Critic | **Hazard**: Exit codes are written for games only, leaving several errors and three commands undefined (§2.2.5). | Give each command its own codes and map every error code. | ACCEPTED | Exit-code table with a row per command group in §2.2.5; every `GymErrorCode` mapped to its exit code in §2.8. Follow-up: `play` and `tournament` also exit 1 when any record could not be written. |
| REV-033 | 🟡 Major | Comprehension | **Hazard**: Two entries on eight seeds make 32 games under §2.2.4, not the 24 stated in G-8 and §4.3.3. | Correct the count or the schedule rule and recheck the 45-minute limit. | ACCEPTED | G-8 and §4.3.3 say 32 games; the limit is 60 minutes on 12 processor threads, seat builds excluded. |
| REV-034 | 🟡 Major | Zoom-Out | **Hazard**: "Stronger" rests on one margin sum that a single lopsided seed can decide (§2.2.4). | Also report per-seed margins, seeds won and the range. | ACCEPTED | `PairingResult` holds per-seed margins, seeds won by each and the smallest and largest; text and Markdown print margin and seeds won; G-11 of the Standard AI's design to need both. |
| REV-035 | 🟡 Major | Comprehension, Hostile Critic | **Hazard**: Cut-short games enter the margin and wins, and there are no counts for divergences or self-play forfeits (§2.2.4). | State how such games count and report each failure type. | ACCEPTED | A round-limit game counts at its totals; a game that is not complete enters no margin or win count and is listed under `incomplete` in pairing and self-play results. Follow-up: an incomplete self-play game enters no milestone tally and no count of competence failures, and `SelfPlayResult.games` counts complete games. Follow-up: `PairingResult.games` counts complete games only, as `SelfPlayResult.games` does. |
| REV-036 | 🟡 Major | Comprehension | **Hazard**: The outputs people read are not specified enough to tell who won, which check failed or which game broke (§2.2.5). | Name the reader, list what each output must tell them and give one example each. | ACCEPTED | §2.2.5 names the reader, says what each form tells per game, pairing, self-play entry and run, and gives a short `text` example; the result types carry what is printed. |
| REV-037 | 🟡 Major | Zoom-Out | **Hazard**: The case for process seats rests on "a program links one version of a crate", which Cargo does not enforce (§1.2). | Correct the premise and record why process isolation is worth its cost, or weigh a linked runner. | ACCEPTED | §1.2 item 2 states the rename-per-revision cost; §2.1 gives the three reasons for process seats. |
| REV-038 | 🟡 Major | Readiness, Zoom-Out, Codebase Details, Comprehension | **Hazard**: The `wasm32` exclusion has no mechanism, and the planned `--workspace` command would compile the crate (INV-7, §4.3.1). | Pick `--exclude` or target gating and give the exact command. | ACCEPTED | The crate's whole content is compiled only off `wasm32`; §4.3.1 names `cargo build --target wasm32-unknown-unknown -p ai_gym`. |
| REV-039 | 🟡 Major | Boundary, Codebase Details | **Hazard**: The design does not say who adds the harness dependency on the gym or that it must be native-only (§1.1, INV-7). | State that the `standard_ai` cut adds it as a native-only dependency and that `standard_ai` never depends on the gym. | ACCEPTED | §3.1 and §2.7: this cut leaves the harness alone; the `standard_ai` cut adds a native-only development dependency; order of work stated. Invariant: `standard_ai` does not depend on `ai_gym` (INV-7). |
| REV-040 | 🟢 Nit | Zoom-Out, Hostile Critic | **Hazard**: A Standard AI within its own 10-minute game limit could break the gym's 45-minute limit (G-8). | State the assumed game time or tie the limit to a measured one. | ACCEPTED | G-8 states that its limit assumes a real-pack game of at most 4 minutes in process. The decided words "a slower AI version fails its own cost goal first" are not written, since the Standard AI's G-7 allows 10 minutes. |
| REV-041 | 🟢 Nit | Zoom-Out | **Hazard**: Uncommitted edits in `crates/standard_ai` block builds although that directory is replaced anyway (§2.6). | Leave that directory out of the uncommitted-changes check. | ACCEPTED | The check covers `crates/` and the root manifests except `crates/standard_ai/src`. |
| REV-042 | 🟢 Nit | Readiness | **Hazard**: No command-line flag keeps steps, so a failed game cannot be saved for study (§2.2.5). | Add a flag or say the option is library-only. | ACCEPTED | `--keep-steps` added to `play` and `tournament`. |
| REV-043 | 🟢 Nit | Codebase Details | **Hazard**: Snapshot owners are `i16` against the engine's `u16` nation slot, with no slot table (§2.3.1). | Record nation identifiers or add a slot table to the header. | ACCEPTED | Header holds `nations`; snapshot owners and ground-unit nations are `i32` indexes into it, -1 for none. |
| REV-044 | 🟢 Nit | Comprehension | **Hazard**: INV-1 says a timeout is marked not repeatable, but the record has no field for it. | Add the field or drop the claim. | ACCEPTED | `repeatable` in the record's result, false for a `Timeout`, `Exited` or `Start` forfeit; G-3 and INV-1 agree. |
| REV-045 | 🟢 Nit | Comprehension | **Hazard**: G-6 requires two or more entries while the tool accepts one. | Make G-6 and §2.2.5 agree. | ACCEPTED | G-6 reads one or more entries; with one the table holds self-play only. |
| REV-046 | 🟢 Nit | Comprehension | **Hazard**: The test "margins that sum to zero across a pair" is unclear when a pair has one margin (§4.3.1). | State the exact property to assert. | ACCEPTED | Test: reversing the entry list gives every pairing the same games and the negated margin. |

#### REV-001: The record cannot support milestone scoring
* **Scope**: G-4, §2.2.3 `score_history`, §2.3.1, §2.4.
* **What's Wrong**: `score_history` sees only the record and the expectations. The record lists control changes for victory hexes only, with no starting holder, and snapshots are off by default. A hex that never changes hands has no holder, so `side_holds`, `side_never_holds` and `side_regains` cannot be decided. A milestone may name any hex, including one with no victory points. `score_peaks` needs the starting total, which is not stored. "At round N" does not say whether the start or end of the round is meant.
* **How to Fix**: Record every victory hex's starting holder and both starting totals. Refuse milestone hexes without victory points, or record control changes for all hexes. State that round-based milestones read the end of the round.

#### REV-002: The idle-unit event cannot be computed and can rarely fire
* **Scope**: §2.3.1 `lost_with_idle_unit`, §2.3.2 `victory_hexes_lost_with_idle_unit`, check C-5.
* **What's Wrong**: The referee must know which unit had no orders, but the report gives only a count. The moment of evaluation is not stated. If it is when the loss is seen, the capturing unit normally sits on the lost hex, within 4 hexes of the defender, so "no enemy within 8 hexes" is false by construction and C-5 passes almost always. The Standard AI's C-5 also says "holding" a hex, which this design drops. §2.3.1 forbids estimating, so the implementer would have to stop.
* **How to Fix**: Define idle from the referee's view, for example a unit named by no applied step in its owner's last power turn, evaluated at the end of that turn, and amend C-5. The alternative is for the report to list unit identifiers, which changes `standard_ai`. Add a test where a known idle defender fails the check.

#### REV-003: Unspent capacity is read too early
* **Scope**: §2.3.1 `capacity_available`, `capacity_unspent`, §2.3.2 `unspent_capacity_percent`.
* **What's Wrong**: The design reads capacity around the strategic stage. The production queue is funded inside `end_turn` (reviewers cite `crates/turn_engine/src/lifecycle.rs`, lines 275 and 276). Capacity about to be spent on production counts as unspent, so check C-2 (at most 20 percent) would fail however well the AI plays.
* **How to Fix**: Read available capacity before the strategic stage and unspent capacity after the referee's `end_turn`. Say what is recorded for a turn that ends in victory with no `end_turn`. Add a test.

#### REV-004: Events decided in `end_turn` are lost
* **Scope**: §2.2.2 steps 4 to 6, §2.3.1.
* **What's Wrong**: Step 4 fills the record and step 5 ends the turn. `end_turn` evaluates capitulations, hex transfers, convoys, round-start events and victory. When it produces the victor, no later read happens, so the last capitulation and final totals are missing. The milestone for Germany's fall could be scored "not met" in the game it decided. In other games the change is recorded one turn late.
* **How to Fix**: Add a read after `end_turn`, also when it ends the game, and credit its events to the completed round. Add a test for each case.

#### REV-005: The judged AI supplies its own grades
* **Scope**: §2.3.1 `PowerRound`, §2.3.2, INV-3, checks C-4 and C-5, goal G-12.
* **What's Wrong**: INV-3 says nothing a seat sends is trusted. Yet `land_contact` and `units_without_orders` come from the seat's report and decide pass or fail. A version can pass through a counting bug or a changed definition; land contact also depends on the AI's own reach setting.
* **How to Fix**: Derive graded figures from the referee's world and the applied steps, with definitions in this design. Keep seat figures as labelled diagnostics. Where one cannot be derived, say it is self-reported and amend INV-3 and the Standard AI's checks.

#### REV-006: The orders ratio mixes domains
* **Scope**: §2.3.2 `units_without_orders_percent`.
* **What's Wrong**: The reported count sums ground units, air wings and naval missions (`crates/standard_ai/src/theater/plan_bundle.rs`), but the divisor is ground units.
* **How to Fix**: Derive a ground-only count, or have the Standard AI's report split the count by domain.

#### REV-007: Strength losses have two sources
* **Scope**: §2.3.1 "Strength lost and destroyed", check C-1.
* **What's Wrong**: The text says both "differences of ground strength by side" and "taken from the combat reports". The difference is wrong because the turn player reinforces units in the same turn, and units can leave without combat. Reports are filtered per side and capped at 1,024 per turn.
* **How to Fix**: Choose one source. Reviewers disagree on which: Zoom-Out proposes comparing each unit's strength in the referee's world around every applied action; Codebase Details and Hostile Critic propose the combat reports returned as each step is applied. Either way, record any cut-off.

#### REV-008: The ten-round loss measure has no base
* **Scope**: §2.3.2 `worst_ten_round_own_turn_loss_percent`, check C-1, goal G-10.
* **What's Wrong**: The base could be strength at the window's start, its average or its peak, and reinforcement makes these differ. Games under ten rounds are not covered. Two implementers would reach different verdicts.
* **How to Fix**: State the base, for example strength at the start of the window, and the short-game rule.

#### REV-009: Supported attacks contradict check C-3
* **Scope**: §2.3.1 `supported_ground_attacks`, §2.3.2 `supported_attack_percent`.
* **What's Wrong**: This design counts close air support or shore bombardment. Comprehension reports that C-3 in the Standard AI's design counts close air support only.
* **How to Fix**: Count close air support only, or amend C-3.

#### REV-010: Bomber terms are undefined
* **Scope**: §2.3.1 `tactical_bombers`, `bombers_may_fly`.
* **What's Wrong**: "May fly" is not defined; the storm rule sits in `naval_and_air_ops`, which is not a listed dependency. The tactical bomber classifier in `standard_ai` is crate-private.
* **How to Fix**: Define the bomber class and "may fly" in this design, and list any dependency they need.

#### REV-011: Checks are not defined
* **Scope**: §2.2.3 `CompetenceResult`, §2.4 `[competence]`.
* **What's Wrong**: "One key per check" is untrue, since two keys are preconditions. The values of `check`, the meaning of `applies`, and the result when a measure is absent (no losses, or contact never regained) are not stated.
* **How to Fix**: Add one table: check name, measure, threshold key, precondition, pass rule, result when absent.

#### REV-012: Three milestones do not fit the format
* **Scope**: §2.4, §2.2.3 `HistoryScore`, Standard AI milestones H-4, H-6, H-10.
* **What's Wrong**: Each needs two conditions. Splitting them gives 15 results instead of 12 and weakens the Standard AI's 6-of-8 goal, because each half can pass in different games.
* **How to Fix**: Allow a list of conditions per milestone, scored as one. Test a half failing, and that H-1 to H-12 are all expressible.

#### REV-013: Baseline mismatch goes undetected
* **Scope**: §1.2 item 4, §2.2.1, §2.3.1 header, §2.5 `ready`, §2.6, INV-5.
* **What's Wrong**: The handshake compares only the protocol number and scenario bundle hash. A seat given as a path can come from any baseline. A stale or uncommitted `ai-gym` build plays `self` on different rules from `rev:` seats if the tree has moved. `rust-toolchain.toml`, `.cargo/config.toml` and build flags are outside the uncommitted-changes check. A mismatch shows mid-game as a forfeit blamed on a seat, or never. Records store no source commits, so a result for a moving branch name cannot be traced.
* **How to Fix**: Compile a baseline identity (commit and dirty flag, or a digest of the rule crates) into every build, plus the AI source commit. Carry both in `ready`, `SeatDescription` and the record header. Refuse a mismatch before the first turn as a setup error. Build `rev:` seats on the running referee's compiled-in baseline. Mark unchecked path seats as not comparable.

#### REV-014: Fog of war is not enforced inside a seat
* **Scope**: §2.1 Seat, §2.7, INV-4.
* **What's Wrong**: The seat hands the AI a full replica. The engine trait exposes the enemy's view, event log and combat reports, and outside the strategic stage the side check allows them. A peeking version plays legal steps with correct hashes and gains margin. Only the Standard AI's own tests forbid it, and the gym does not run them.
* **How to Fix**: Wrap both seat kinds' engines so only permitted calls pass and others become a named fault; `crates/standard_ai/tests/common/watched_engine.rs` shows this is feasible. Otherwise restate INV-4 as "the referee leaks nothing" and name the candidate's tests as the gate.

#### REV-015: Wire types may differ between versions
* **Scope**: §2.1 dependency list, §2.5 `played` and `failed`, §2.7.
* **What's Wrong**: §2.7 says the Standard AI's §2.2.9 keeps `PowerTurnReport` stable; that section promises only `play_power_turn` and `TurnOptions`. A changed report field or a new error code would stop an old seat building or cause a `Protocol` forfeit without a protocol number change. §2.1 also omits `StandardAiError` and `StandardAiErrorCode`, which `failed` needs.
* **How to Fix**: Define a small gym-owned report and send the error code as a string, or amend §2.2.9 to freeze the exact types and fields. Correct the dependency list; the brief's cut entry names the same four items.

#### REV-016: `git worktree` breaks no-interference
* **Scope**: §2.1 diagram, §2.6, G-7, INV-6, §4.3.1.
* **What's Wrong**: `git worktree add` registers the copy under the caller's `.git/worktrees` and can run its `post-checkout` hook. The default work directory is under `target/`, so `cargo clean` leaves stale registrations that block a later add. The planned test checks only tree, index and branches.
* **How to Fix**: Use `git archive` unpacked in the work directory or a local clone there with hooks disabled, or state the metadata write as an exception with cleanup. Keep the dirty check from refreshing the index. Extend the test to `.git/worktrees`, refs and stash.

#### REV-017: The referee's world access is not authorized
* **Scope**: §2.1 Referee, INV-4, INV-7, `turn_engine` design §2.7 (ARCHITECTURAL_DIVERGENCE).
* **What's Wrong**: "Reads the whole world" can only mean `TurnEngine::world()`; the observer view is refused until there is a victor. The `turn_engine` design reserves `world()` for `match_protocol` and test fixtures. INV-7 says no other crate changes, and the upstream rule is left contradicted.
* **How to Fix**: Name the call, limit it to referee and record code, forbid it in seat code, and amend `turn_engine` §2.7. List that document change in §3.1.

#### REV-018: Entry names are unsafe as file names
* **Scope**: §2.2.4 `record_dir`, §2.2.5 entry syntax, INV-6.
* **What's Wrong**: The default name is the source text. `rev:origin/candidate` contains a slash; an absolute seat path replaces the record directory when joined; `..` can escape it. Duplicate names overwrite records and merge in the table. The failure may appear only after a game finishes.
* **How to Fix**: Allow a small safe character set, derive a default by a stated rule, refuse duplicates with exit code 2, state the overwrite rule and check the directory before any game.

#### REV-019: Trust in candidates is unstated
* **Scope**: §1.2 item 3, §2.11.
* **What's Wrong**: §2.11 calls a seat code from the repository's history, but any fetched remote branch can be an entry and runs with the user's rights at build and play time.
* **How to Fix**: State that the author must be trusted, naming a revision is the caller's approval to run it, and sandboxing is out of scope.

#### REV-020: The builder takes more than the AI rules
* **Scope**: §2.6 steps 3 and 4.
* **What's Wrong**: A candidate is meant to change only `crates/standard_ai/src` and two documents, but the whole directory is copied, including `Cargo.toml` and any `build.rs`. Changed dependencies either fail or rewrite the lock file.
* **How to Fix**: Overlay only `src` and keep the baseline's manifest, build with `--locked`, and report other changed paths. Note that the brief's cut entry says "the content of `crates/standard_ai`" and would need the same change.

#### REV-021: Library contracts are missing
* **Scope**: §2.2.3, §2.2.4, §2.6, §4.1.
* **What's Wrong**: `Entry`, `Expectations`, `CompetenceThresholds`, `MilestoneTally` and the game outcome type lack definitions. The builder has no operation, although a test drives it on a scratch repository while §2.6 fixes it to the gym's own repository. `TournamentPlan` has no work directory or repository, and it is unstated who builds `rev:` entries or how an installed tool finds the repository.
* **How to Fix**: Define `Entry` (in-process, program path or revision), nest thresholds in `Expectations`, pin a builder operation taking repository, work directory and revision, say who calls it, and add its §4.1 row.

#### REV-022: Unbuildable entries have two behaviours
* **Scope**: §2.6, §2.8, §2.2.5.
* **What's Wrong**: `GymErrorCode::SeatBuild` implies `run_tournament` fails, while §2.6 says the entry takes no part. The table has no place to show an excluded entry.
* **How to Fix**: Say when `SeatBuild` is returned and where exclusions appear.

#### REV-023: Scoring inputs are incomplete
* **Scope**: §2.2.3 `load_expectations`, §2.2.5 `score`, §2.8.
* **What's Wrong**: Refusing off-map hexes and unknown nations needs the scenario, which neither the function nor `score` receives. There is no record loader, no error code for an unreadable record, no statement that records deserialize, and no rule for a record from a different scenario.
* **How to Fix**: Use `load_expectations(path, &StaticScenario)`, add `--scenario` to `score`, add `load_record` with an error code, and refuse a mismatched bundle hash.

#### REV-024: The fault taxonomy does not fit
* **Scope**: G-2, §2.2.1, §2.2.2, §2.3.1, §2.5.
* **What's Wrong**: A wrong hash is a forfeit in G-2 but `Diverged` also exists. A failed `observe` yields `Diverged`, which no `SeatFaultKind` can express, and its `failed` code type has no value for it. A protocol or scenario mismatch has no kind, and it is unclear who is named if both seats are wrong. `ForeignStep` has no clear trigger.
* **How to Fix**: Add one table of trigger, fault kind and outcome, and define or remove `ForeignStep`.

#### REV-025: Engine failures are not counted
* **Scope**: §2.2.4 `valid`, §2.2.5 exit codes.
* **What's Wrong**: Only forfeits and divergences invalidate a pairing or give exit code 1, so a broken engine can produce a margin shown as valid.
* **How to Fix**: Count every outcome other than victory or round limit as invalid and non-zero.

#### REV-026: An open strategic stage is not a fault
* **Scope**: §2.2.2 steps 2 to 5.
* **What's Wrong**: A seat can send `begin_stage2` without `finish_stage2`; every step is legal and hashes match. `end_turn` then fails and the seat's error becomes `EngineFailure`.
* **How to Fix**: Fault a turn that does not end in a state that can be ended, unless there is a victor.

#### REV-027: Victory during the strategic stage
* **Scope**: §2.2.2 steps 4 to 6.
* **What's Wrong**: The engine then refuses `finish_stage2` and `victory_points()`, yet the record requires both totals. Step 6 sends an end-of-turn step that does not exist after a victory.
* **How to Fix**: Keep the last readable totals, as the Standard AI's runner does, or compute them from the world, and define the final message to seats.

#### REV-028: Faults are misattributed
* **Scope**: §2.5 `failed`.
* **What's Wrong**: An engine or executor fault hits the playing seat first and is recorded as `AiError`, and the applied steps are discarded. The protocol sends steps that nothing uses.
* **How to Fix**: Keep code and steps in the record and classify engine faults apart. Conciseness offers dropping the field as the other option, which would lose the evidence.

#### REV-029: A run can hang
* **Scope**: §2.2.1 `ProcessSeat`, §2.5, `--turn-timeout-seconds`.
* **What's Wrong**: A large `observe` line can fill the pipe, so the referee blocks while writing and never starts the reply timer. Undrained standard error can block the seat. The planned small-message test would pass. It is also unsaid that the limit covers `hello` and `observe`.
* **How to Fix**: One deadline covers write and full reply, then kill and reap. Drain standard error with a line cap, and make a seat exit when its input closes. Test with a message larger than the pipe buffer.

#### REV-030: One fault loses the tournament
* **Scope**: §2.2.4 `run_tournament`, §2.8.
* **What's Wrong**: The function returns a full table or an error, contradicting "what was played is still printed". Panic containment for the in-process AI is unstated, although `play_game` never panics.
* **How to Fix**: Turn per-game infrastructure failures into outcomes, write each record as its game ends and return the partial table.

#### REV-031: The seat cache can serve a bad build
* **Scope**: §2.6.
* **What's Wrong**: A seat is reused whenever one exists. Nothing requires publishing only complete builds or stops two processes building the same pair. An inherited `CARGO_TARGET_DIR` sends all builds to one output path.
* **How to Fix**: Lock per pair, set the target directory, publish by atomic rename and verify the seat's identity before reuse.

#### REV-032: Exit codes are incomplete
* **Scope**: §2.2.5, §2.8.
* **What's Wrong**: `SeatStart`, `RecordWrite` and `WorkerFailed` have no code. `build` success, a dirty tree and an unknown revision are unclear. `score` does not say whether failed milestones, checks or saved forfeits change the code. `seat` defines only the `stop` exit.
* **How to Fix**: Give each command its own rows with one meaning per code.

#### REV-033: The game count is wrong
* **Scope**: G-8, §2.2.4, §4.3.3.
* **What's Wrong**: One pair over eight seeds in both seatings is 16 games, and two self-play sets add 16, for 32. The design says 24.
* **How to Fix**: Change to 32 and recheck the time budget, or change the schedule.

#### REV-034: The verdict hides spread
* **Scope**: §1.4 pairing margin, §2.2.4, G-6.
* **What's Wrong**: One lopsided seed can outweigh seven small losses, and repeated tuning on the same eight seeds goes unseen.
* **How to Fix**: Add per-seed margins, seeds won and smallest and largest margin, and recommend a second seed list for confirmation. Any change to the Standard AI's strength rule belongs in that design.

#### REV-035: Failed games distort the figures
* **Scope**: §2.2.4 `PairingResult`, `SelfPlayResult`.
* **What's Wrong**: The margin mixes finished and cut-short games. Divergences and engine failures are not counted, self-play has no forfeit field, and how a forfeit counts in wins is unstated.
* **How to Fix**: Report the margin over completed seating pairs with the number of games covered, plus counts of each failure type.

#### REV-036: Outputs for people are unspecified
* **Scope**: §2.2.3, §2.2.4, §2.2.5.
* **What's Wrong**: The `play` line has no content and no option chooses lines or records. `markdown` has no meaning for `play` or `score`. The margin's direction is unlabelled, "wins by side" in G-6 conflicts with wins by entry, score reports omit milestone text, checks show raw identifiers, and a failure names a side but not the entry, seed or seating.
* **How to Fix**: Name the reader, state what each output must tell them, define formats per command and show one example table and score report.

#### REV-037: The process-seat rationale is inaccurate
* **Scope**: §1.2 item 2, §2.1, §2.5, G-8.
* **What's Wrong**: Cargo can link two versions of a crate through renamed dependencies, and `play_power_turn` is generic over the engine. A linked runner would remove the protocol, replicas and hash exchange. Process seats do contain crashes and hangs and are built once per version, but the design does not argue this. Zoom-Out did not test the linked build; two same-version path packages may collide in the lock file.
* **How to Fix**: Correct the sentence and record why processes are chosen. The brief's cut entry already names process seats, so adopting a linked runner would change the brief too.

#### REV-038: The `wasm32` exclusion is unspecified
* **Scope**: INV-7, §4.3.1, root `Cargo.toml`.
* **What's Wrong**: `--workspace` selects every member. The text says the crate is "left out" without saying how, or whether it joins `default-members`.
* **How to Fix**: Use `--exclude ai_gym` or gate the library and binary by target, reword INV-7 to match and give the command.

#### REV-039: The harness dependency has no owner
* **Scope**: §1.1, INV-7, Standard AI design §2.2.7.
* **What's Wrong**: The harness will use this library, yet this cut changes no other crate and the Standard AI's design gives the harness only `standard_ai` and `turn_engine`. The harness also has `wasm32` tests.
* **How to Fix**: State that the `standard_ai` cut adds a native-only dependency and that the `standard_ai` library never depends on `ai_gym`.

#### REV-040: The time limits do not fit together
* **Scope**: G-8.
* **What's Wrong**: The Standard AI may take 10 minutes a game and process seats three times that, which breaks 45 minutes. Reviewers note the current measured 175 seconds per game would pass.
* **How to Fix**: State the assumed game time or express the goal relative to it. See REV-033.

#### REV-041: The dirty check is too strict
* **Scope**: §2.6 step 2.
* **What's Wrong**: The next AI version cannot be edited while committed versions are compared.
* **How to Fix**: Exclude `crates/standard_ai` from the check, once REV-013 settles how the in-process `self` build is identified. REV-013 asks for other inputs to be added to the same check.

#### REV-042: Steps cannot be kept from the tool
* **Scope**: §2.2.5, `GameOptions.keep_steps`.
* **What's Wrong**: An operator cannot save the steps of a forfeited or diverged game.
* **How to Fix**: Add a flag or say the option is library-only.

#### REV-043: Snapshot owners cannot be decoded
* **Scope**: §2.3.1 `snapshots`.
* **What's Wrong**: `owners: Vec<i16>` does not match `NationSlot(u16)`, and no table maps slots to nations.
* **How to Fix**: Record nation identifiers or add the table.

#### REV-044: The repeatability mark has no field
* **Scope**: INV-1, §2.3.1.
* **What's Wrong**: A time-limit forfeit is said to be marked, but nothing in the record holds the mark.
* **How to Fix**: Add the field, or state that the `Timeout` fault is the mark.

#### REV-045: Entry minimum disagrees
* **Scope**: G-6, §2.2.5.
* **What's Wrong**: G-6 says two or more entries; the tool runs self-play with one.
* **How to Fix**: Make G-6 say one or more, or refuse one entry.

#### REV-046: A test property is unclear
* **Scope**: §4.3.1 tournament test.
* **What's Wrong**: Each pair has a single margin, so "sum to zero across a pair" has no clear meaning.
* **How to Fix**: State it, for example that swapping the entry order negates the margin.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-047 | 🟢 Nit | Boundary | **Hazard**: A revision starting with a dash can be read by `git` as an option, and a tag or tree may not be a commit (§2.6). | [DEFERRED_TO_IMPLEMENTATION] Use `git rev-parse --verify --end-of-options` with a commit suffix and accept only a full identifier. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: resolve with `git rev-parse --verify --end-of-options <revision>^{commit}` and use only the full commit identifier afterwards. |
| REV-048 | 🟢 Nit | Boundary, Readiness | **Hazard**: The JSON form of a step has no stated owner and its use in records is unstated (§2.3.1, §2.5). | [DEFERRED_TO_IMPLEMENTATION] Keep a private gym step type used by both the protocol and records. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: one private step type of the gym serves the protocol and the record. |
| REV-049 | 🟢 Nit | Zoom-Out | **Hazard**: Existing replay, line-reading, seed-parsing and scenario-loading code is not named for reuse or duplication (§2.1, §2.5). | [DEFERRED_TO_IMPLEMENTATION] Use `turn_engine::replay_steps` for `observe` and duplicate the private helpers deliberately. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: reuse public functions of `turn_engine` and `scenario_schema`; for a private `standard_ai` helper the build decides between exporting it and a small separate implementation, under the rule against copied helpers. |
| REV-050 | 🟢 Nit | Hostile Critic | **Hazard**: Seat builds have no time limit or cleanup rule, so disk use grows without bound (§2.6). | [DEFERRED_TO_IMPLEMENTATION] Keep only the program and its identity after a build and document clearing the cache. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: keep only the seat program and its identity file per seat, one shared build directory, and document clearing the work directory in the hand-off notes. |

#### REV-047: Revision text reaches `git` unguarded
* **Scope**: §2.6, §2.11.
* **What's Wrong**: An argument list stops shell injection but not option injection.
* **How to Fix**: Verify with end-of-options and a commit suffix.

#### REV-048: Step form ownership
* **Scope**: §2.3.1 `steps`, §2.5.
* **What's Wrong**: `ReplayStep` has no serialized form of its own, and other tools could come to rely on the gym's.
* **How to Fix**: Say it is private to the gym and covered by its protocol number.

#### REV-049: Reuse is not named
* **Scope**: §2.1, §2.2.1, §2.5.
* **What's Wrong**: `replay_steps` is public. The stdio line reader, seed parser and scenario loader elsewhere are private and INV-7 forbids changing them.
* **How to Fix**: Reuse the public function and accept the duplicates.

#### REV-050: Builds are unbounded
* **Scope**: §2.6, `--work-dir`.
* **What's Wrong**: Each commit pair keeps a release build tree, and a stuck build has no limit.
* **How to Fix**: Prune after success and say how to clear the cache.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-051 | 🟡 Major | Boundary, Zoom-Out, Comprehension, Codebase Details, Readiness | **Hazard**: The brief was said not to register `ai_gym` or list it under its core invariants (ARCHITECTURAL_DIVERGENCE). | No design change, since the brief now registers the cut and its notes record the missing invariant listings. | REJECTED | No design change: the brief registers the cut in Section 5 and its Section 6 records that the core-invariant lists do not yet name it. |
| REV-052 | 🟡 Major | Boundary | **Hazard**: `ai_gym` and `standard_ai` need each other with no stated build order. | No design change, since the brief's notes state that the gym is built first on version 1. | REJECTED | No separate change: the order is stated in the brief's Section 6 and, by REV-039, in §3.1 of the design. |

#### REV-051: Brief registration is already handled
* **Scope**: Brief Sections 1, 3, 5 and 6.
* **What's Wrong**: The cut entry, graph edges and workspace row now exist. Section 6 records that the "Applies to" lists of CINV-1, CINV-2 and CINV-4 still omit `ai_gym`. Section 3 still counts 17 cuts.
* **How to Fix**: Add the cut to those three lists at the next brief edit. The separate world-access question stays open as REV-017.

#### REV-052: Build order is recorded
* **Scope**: Brief Section 6, `standard_ai` notes.
* **What's Wrong**: The finding was written before or without that note, which says the `standard_ai` cut is finalized after the gym is built.
* **How to Fix**: Nothing on order. The dependency ownership point stays open as REV-039.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-053 | 🟢 Nit | Conciseness | **Hazard**: §2.11 mostly restates §2.4 to §2.6. | Keep only the two facts stated nowhere else. | ACCEPTED | §2.11 keeps the trust statement and that seat output is untrusted; strict parsing of records moved to `load_record`. |
| REV-054 | 🟢 Nit | Conciseness | **Hazard**: The §2.1 bullets and §2.7 repeat later sections and each other. | Cut the repeats, fold §2.7 into §2.1 and repoint G-1. | ACCEPTED | Repeats removed from §2.1; §2.7 stays as the one list of what the gym needs of `standard_ai` and what that design must reword. |
| REV-055 | 🟢 Nit | Conciseness | **Hazard**: Scope is listed in INV-7, §3.1 and §4.3.1 with different path lists. | Make §3.1 the only list and cite it. | ACCEPTED | §3.1 is the only list of paths; INV-7 and §4.3.1 cite it. |
| REV-056 | 🟢 Nit | Conciseness | **Hazard**: G-6, §1.1, §2.3.2 and §3.2 restate contracts and ownership. | Delete the duplicates and point to the owning section. | ACCEPTED | Duplicates deleted in G-6, §1.1, §2.3.2 and §3.2, with pointers to the owning sections where a reader needs them. |
| REV-057 | 🟢 Nit | Conciseness | **Hazard**: Fault handling is spread over five places. | Replace the scattered sentences with the table from REV-024. | ACCEPTED | Scattered sentences now point to the fault table of §2.2.2, which also takes the `hello` and refused `end_turn` triggers. |
| REV-058 | 🟢 Nit | Conciseness | **Hazard**: Front matter lists only `standard_ai` while the brief also lists `turn_engine` (ARCHITECTURAL_DIVERGENCE). | Add `turn_engine` to `sdd_depends_on` unless only unmerged cuts belong there. | ACCEPTED | `sdd_depends_on: turn_engine, standard_ai`. |
| REV-059 | 🟢 Nit | Comprehension | **Hazard**: The design uses `CINV-` identifiers without saying where they are defined. | Add the brief to §1.4. | ACCEPTED | §1.4 defines `CINV-` identifiers as the core invariants of the architecture brief, Section 1. |

#### REV-053: Trust section repeats
* **Scope**: §2.11.
* **What's Wrong**: Line limits, step validation, identifier use and no downloading are stated elsewhere.
* **How to Fix**: Keep that seats run with the user's rights and records are parsed strictly, and cite the rest.

#### REV-054: Component text repeats
* **Scope**: §2.1, §2.7.
* **What's Wrong**: The bullets restate the diagram, §2.2.2 and §2.6, and the imported items are listed twice.
* **How to Fix**: Keep that the referee decides nothing for a power, a seat is a replica, and why `run_match` is not used.

#### REV-055: Scope lists have drifted
* **Scope**: INV-7, §3.1, §4.3.1.
* **What's Wrong**: The three lists name different paths.
* **How to Fix**: Keep one list.

#### REV-056: Contracts are restated
* **Scope**: G-6, §1.1, §2.3.2, §3.2.
* **What's Wrong**: The pairing rule and milestone ownership appear more than once.
* **How to Fix**: State each once.

#### REV-057: Fault text is scattered
* **Scope**: G-2, §2.2.1, §2.2.2, §2.3.1, §2.5.
* **What's Wrong**: A reader must assemble trigger, kind and outcome.
* **How to Fix**: Consolidate when fixing REV-024.

#### REV-058: Front matter dependency
* **Scope**: Line 7.
* **What's Wrong**: It omits `turn_engine`.
* **How to Fix**: Add it, or confirm the field's meaning.

#### REV-059: Invariant source unnamed
* **Scope**: §1.4, §2.9.
* **What's Wrong**: A reader cannot find CINV-1, CINV-2 or CINV-4 from the design.
* **How to Fix**: Reference `docs/openspec/architecture_brief.md`.

## Clean Architectural Passes

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* Boundary: the `module` archetype fits, with no silent downgrade, and no LLM or agent runs in this cut.
* Zoom-Out: the cut addresses its stated problem, calls no external service or model, and no platform feature makes it redundant. It did not check the currency of the pinned crates.
* Implementation Readiness: no walking skeleton is needed, deliverables are unchecked and not duplicated, every goal and invariant has a coverage row, `Eval Scope: None` is right and §4.3.3 has live checks of the output. A missing builder row in §4.1 is part of REV-021.
* Conciseness: no code blocks beyond the diagram and no sprawling error matrix.
* Hostile Critic: the referee and replica model is sound.

## Iteration 2 Review Findings

The verdict is **PASSED**: no blocker stands and no reviewer dropped out. Triage of iteration 2 is closed: all 42 findings below (17 majors and 25 nits) have a disposition (37 accepted, 5 deferred to implementation, none rejected).

| Table | Blocker | Major | Nit |
| :--- | :---: | :---: | :---: |
| 1. Macro architecture | 0 | 17 | 14 |
| 2. Implementation deferrals | 0 | 0 | 5 |
| 3. Relitigation | 0 | 0 | 0 |
| 4. Formatting and mechanical quality | 0 | 0 | 6 |

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module). The other seven lenses all replied, with no retries.
* ReviewDispatch: `batch (grouped results); peak 4/4; eligible 7; delivery`. The four heavy reviewers were requested at `opus` with `medium` effort, and the host reported no rejection or substitution.
* `architecture_triage_log.md` does not exist. The synthesizer read brief lines 1 to 90 and 565 to 643; Section 4 of the brief was not read.
* Conciseness reports that one text search of its own returned file names, some of them other cuts' review files, and that it opened none.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-060 | 🟡 Major | Boundary, Comprehension, Hostile Critic | **Hazard**: One adapter from the baseline must compile against every version's report and error items, which nothing keeps stable, so a rename cuts older versions off from newer ones (§2.7, §2.6, G-1; follows REV-015). | Add those items to the stable entry point that §2.7 asks of the Standard AI's design, and drop the "one-line change" claim. | ACCEPTED | §2.7 asks that the Standard AI's stable entry point also cover the report and error items the adapter reads, each keeping name, type and meaning, new fields free; the one-line-change claim is replaced by the rule that these items are not renamed between compared versions. Invariant: every version that keeps the stable entry point builds as a seat on any later baseline. |
| REV-061 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: The `Start` forfeit has no path into `play_game`, and the record cannot describe a seat that never started (§2.2.1, §2.2.2, §2.3.1). | Let `play_game` take a failed start per side, make the description and AI version optional and fix one JSON form for an absent commit. | ACCEPTED | `play_game` takes a `SeatSlot` per side; a `NotStarted` slot forfeits with `Start` before any step, the Allied side first; the header holds both entry names and optional descriptions; `SelfPlayResult.ai_version` is optional; an absent commit is `null` in JSON and `unknown` only in text and Markdown. Invariant: a seat that cannot be started gives a well-formed record of a forfeit. |
| REV-062 | 🟡 Major | Comprehension, Codebase Details | **Hazard**: `build_seat` does not return the identity file that `ProcessSeat::spawn` needs, so a library caller can silently skip the baseline check (§2.2.1, §2.6). | Add `identity_file` to `BuiltSeat`, or let `spawn` take the built seat. | ACCEPTED | `BuiltSeat.identity_file` added; the file lies beside the program under its file name with `.identity.json` appended; a caller passes it to `ProcessSeat::spawn`. |
| REV-063 | 🟡 Major | Comprehension, Readiness, Codebase Details | **Hazard**: The record does not say what a `PowerRound` holds for a power that took no turn in a round, which changes several measures and checks (§2.3.1, §2.3.2). | Hold rows only for powers that played, or mark the row, and say that measures skip the others. | ACCEPTED | A round row holds a `PowerRound`, now with `major_power_id`, only for a power that took a turn; measures read only existing rows, a ten-round window with no row in its first round is skipped and `rounds_at_war` counts rows. Invariant: no figure is invented for a power that did not play. |
| REV-064 | 🟡 Major | Comprehension, Readiness | **Hazard**: "At war" is never defined although land contact and four measures depend on it, and the code offers two readings (§2.3.1, INV-3). | Define it once for the power and for its enemies. | ACCEPTED | §1.4 defines at war as `sim_core::can_attack_or_raid` holding against at least one nation, and a nation at war with the power by the same rule; the `belligerent` flag alone is not used. |
| REV-065 | 🟡 Major | Comprehension | **Hazard**: Holding the capital, a side holding a hex, the side of a neutral hex and "capacity" are undefined (§2.3.1, §2.3.2, §2.4). | Define each with its engine source and give the side fields a neutral value. | ACCEPTED | §1.4 defines a side holding a hex, the side of a hex (`allies`, `axis` or `neutral`), holding the capital and capacity (`available_ic`); milestone conditions name only `allies` or `axis`. |
| REV-066 | 🟡 Major | Codebase Details | **Hazard**: A neutral's victory hex that changes side in a strategic stage counts as `lost_undefended`, with no major power to name (§2.3.1, INV-8). | Count `lost_undefended` only for a change from one playable side to the other, and test the neutral case. | ACCEPTED | `lost_undefended` needs a change from one playable side to the other; a change from or to `neutral` is only a control change; the test covers a neutral's hex. Invariant: every `lost_undefended` event names a major power that lost the hex to the other side. |
| REV-067 | 🟡 Major | Zoom-Out | **Hazard**: A rear unit whose only action is to entrench counts as employed, so the idle figures miss the idleness they should catch (§2.3.1, §2.3.2). | Do not count `EntrenchUnit` as naming a unit, and test it in the undefended-loss case. | ACCEPTED | An applied `EntrenchUnit` action does not name its unit; the `rear_idle_units` row says the pack's threshold leaves room for garrisons; the idle unit of the test entrenches. |
| REV-068 | 🟡 Major | Comprehension | **Hazard**: The `score_peaks` condition has keys but no meaning, and two readings score one record differently (§2.4). | Define the rounds compared, ties and early endings, and how `side` values are spelled. | ACCEPTED | `score_peaks` is judged on the side's highest total and the first round that reached it, which must lie in the window with at least the stated percentage of the starting total; early endings stated; `side` is `allies` or `axis`; short TOML example added. |
| REV-069 | 🟡 Major | Comprehension | **Hazard**: `never_capitulates`, `side_never_holds` and `victor` have no window, so their result in a forfeited or round-limited game is undefined (§2.4). | State each kind's result and note for every outcome. | ACCEPTED | §2.4 has a table of results and notes for `Victory`, `RoundLimitReached`, `Forfeit` and `EngineFailure`; a `side_holds` round never played and a `side_regains` window not played to its end stay not met. Invariant: every condition kind has one result and one note for every outcome. Follow-up: when a game ends by `Victory` or `RoundLimitReached` inside a `side_regains` window, the condition is judged on the rounds played: met when the side holds the hex from some round of the window to the end of the game, after the other side held it; forfeits and engine failures keep the rule above. |
| REV-070 | 🟡 Major | Hostile Critic | **Hazard**: A seat that fails the last `observe` after `end_turn` has produced a victor may turn a decided game into a forfeit (§2.2.2, G-2). | Make a victory final, send only `stop` after it, and say whether the exchange before a round-limit stop can forfeit. | ACCEPTED | Once the referee's engine reports a victor the outcome is `Victory`, with no further hash comparison and no exchange but `stop`; a round-limit stop completes its last exchange, which can forfeit; test added. Invariant: no fault of a seat changes a game that the engine has decided. |
| REV-071 | 🟡 Major | Hostile Critic | **Hazard**: `build_seat` reads the checked-out commit on every build, so a commit or edit during a run spoils or drops later seats (§2.2.1, §2.2.4, §2.6, INV-5). | Resolve and check the baseline once per run and pass that commit to every build. | ACCEPTED | `resolve_baseline` resolves and checks the baseline once per run or build; `build_seat` takes that commit and reads nothing from the working tree; builder test extended. Invariant: all seats of a run are built on the commit resolved at its start. Follow-up: `resolve_baseline` returns `Baseline { commit, clean }` and fails only without a checked-out commit; a run always records the commit and compares every seat with an identity file with it; `build_seat` takes the `Baseline` and refuses one that is not clean, and `play` and `tournament` leave those revision entries out. Invariant: a run has a baseline commit whenever the repository has one. Follow-up: the record header, the `TournamentTable` header and `GameOptions` carry `baseline_clean: Option<bool>` beside `baseline_commit` (absent when the run has no baseline commit), and `text` and `markdown` print "baseline has uncommitted changes" beside the commit when it is false, because the gym's own seat (`self`) and the referee then come from a tree that the commit does not describe. |
| REV-072 | 🟡 Major | Hostile Critic | **Hazard**: Killing the seat process does not end an exchange when a child of it holds the pipes, so INV-9 and the invariant of REV-029 do not hold (§2.5). | Never wait on a killed seat's pipes or readers, by ending its process group or abandoning the readers, and test it. | ACCEPTED | After the deadline or on drop the referee never waits on the seat's streams or readers; on Unix the seat's process group is ended; the hand-off notes record the limit elsewhere; test added. Invariant: the referee never waits on a seat beyond the deadline. Follow-up: on Unix the process group is ended with the system `kill` program, so no crate is added; a seat exits when its standard input reaches its end, and one that no longer reads can outlive an interrupted run, which the hand-off notes say. Follow-up: the `seat` row of the exit-code table gives exit 0 also when the seat's standard input ends. |
| REV-073 | 🟡 Major | Zoom-Out | **Hazard**: Every tournament plays all pairs, so its cost grows with the square of the number of versions although only the new version's games are needed (§2.2.4, G-6, G-8). | Add an optional candidate entry that limits play to its pairings and self-play, and state the three-entry cost in G-8. | ACCEPTED | `TournamentPlan.candidate` and `--candidate <name>` play only that entry's pairings and self-play; an unknown name is `BadArguments`; G-6, G-8 (40 games within 75 minutes) and the tournament test updated. |
| REV-074 | 🟡 Major | Comprehension | **Hazard**: The text and Markdown output does not tell why a game broke: no fault message, no mismatched value and no mark that it may not recur (§2.2.5; follows REV-036). | Print the message with game and side, the failed check and both values for `Mismatch`, and a mark for `repeatable: false`. | ACCEPTED | `text` and `markdown` print for each forfeited game the game, side and entry, fault kind and code and message; a `Mismatch` message names the check and both values; a non-repeatable forfeit is marked "may not recur"; example line added. |
| REV-075 | 🟡 Major | Comprehension | **Hazard**: Self-play lists only failed checks, so "none failed" looks the same as "nothing was checked" (§2.2.4, §2.2.5). | Report how many checks ran, passed and did not apply. | ACCEPTED | `SelfPlayResult.competence_checks` counts applied, passed and not applicable checks; the output prints the counts or says that no thresholds were given. |
| REV-076 | 🟡 Major | Readiness | **Hazard**: The `json` form of `play` drops the history score, and that of `score` has no named type or record identity (§2.2.5, §2.2.3). | Name one result type per command that holds the scores and says which game they belong to. | ACCEPTED | `json` results named: `Vec<PlayResult>`, `Vec<ScoreResult>` and `TournamentTable`; the two new types are listed in §2.2.3. Follow-up: `ScoreResult` also holds `final_round` and the two optional final victory-point totals of the record. |
| REV-077 | 🟢 Nit | Boundary, Comprehension, Codebase Details, Hostile Critic | **Hazard**: A version that ignores a refused query and returns a normal turn has no defined outcome (§2.2.1, §2.5). | Have the restricted engine remember the refusal so that the seat reports `ForbiddenQuery` whatever the AI returns. | ACCEPTED | The restricted engine remembers a refused query and the turn is `ForbiddenQuery` however the AI's call ends. Invariant: a refused query always forfeits the turn. |
| REV-078 | 🟢 Nit | Boundary, Hostile Critic | **Hazard**: The restricted engine forwards `end_turn`, after which the enemy's view passes as the active side's (§2.2.1, INV-4). | Fix the permitted side when the turn starts and refuse `end_turn`. | ACCEPTED | The permitted side is fixed at the start of the turn and `end_turn` is refused; such a turn is reported with the reserved code `ForeignStep` and recorded as that fault. |
| REV-079 | 🟢 Nit | Boundary, Hostile Critic, Comprehension | **Hazard**: Names may contain `__`, so two games can write one record file and one is lost silently (§2.2.4, §2.2.5; left by REV-018). | Refuse `__` and edge underscores in names, or use a separator outside the name pattern. | ACCEPTED | Record files are named `<allies>+<axis>+<seed>.json`. Invariant: two different games of a run never share a record file. |
| REV-080 | 🟢 Nit | Boundary | **Hazard**: A built seat entered by its printed path carries no identity, so the refusal INV-5 promises does not apply to it (§2.2.1). | Read an identity file lying beside a program entry, or limit INV-5 to `rev:` entries. | ACCEPTED | An identity file beside a program entry makes it a built seat, baseline check included; INV-5 speaks of a seat with an identity file and says what holds a program without one. |
| REV-081 | 🟢 Nit | Codebase Details | **Hazard**: A wing grounded by storm or an inactive nation still counts as support, so weather does not lower the measure as §2.3.2 and REV-010 assume (§2.3.1). | Require no storm at target or airfield and an active nation in the definition of a supported attack. | ACCEPTED | A supported ground attack needs a friendly air wing with a close-air-support directive whose sector covers the target hex, no storm at the target hex or at the wing's airfield and the wing's nation active, the conditions under which the engine lets the wing support; §2.3.2 still says that weather lowers the measure. |
| REV-082 | 🟢 Nit | Hostile Critic | **Hazard**: Forfeits and engine failures have no rule for final totals and a hash that cannot be read or never existed (§2.3.1, §2.2.4). | Apply the last-readable rule to every outcome and make the values optional. | ACCEPTED | Final victory-point totals and `final_state_hash` are optional, in the record and in `GameLine`: for every outcome the last values the referee could read, absent for an engine that could not be created and for a seat that did not start; INV-8's sentence on final totals speaks of complete games. Follow-up: the only rule is the last values the referee could read, so a game that forfeits before any step (a `Start` or `Mismatch` fault) has as its final values the totals and state hash read right after the engine was created; they are absent only when the engine could not be created, which replaces their absence for a seat that did not start. |
| REV-083 | 🟢 Nit | Hostile Critic | **Hazard**: Capitulations or a victory that happen when the engine is created precede the first read, so INV-8 can miss them (§2.2.2). | Read once after creation, record what it finds and end a game already won. | ACCEPTED | The referee reads right after creating the engine and before checking the seats: the read fixes the header's starting holders and totals, records nations already capitulated as capitulations of round 1 and ends a game already won as `Victory` with `final_round` 0; an engine that cannot be created is `EngineFailure`. Follow-up: the header's two starting victory-point totals are optional; in the record of a game whose engine could not be created they are absent and `victory_hexes` is empty, and in every other record they are present. |
| REV-084 | 🟢 Nit | Comprehension | **Hazard**: The `land_contact` value when contact never follows, and the verdict when the game ends before the deadline, are undefined (§2.3.2). | Give no value for no contact and say whether an unexpired deadline fails. | ACCEPTED | `value` is the number of rounds until contact, absent when contact never followed; a game that ended before the deadline had passed, with no contact, gives `applies: false`, and only a deadline that ran out is a failure. |
| REV-085 | 🟢 Nit | Comprehension | **Hazard**: `ten_round_loss` has no precondition while the Standard AI's C-1 opens with one, and §2.7 does not list C-1 (ARCHITECTURAL_DIVERGENCE). | Add C-1 to the amendments of §2.7, or give the check the same precondition. | ACCEPTED | §2.7 asks that C-1 be reworded into the gym's two checks: `exchange`, with its precondition of attacks, and `ten_round_loss`, which applies to every power. |
| REV-086 | 🟢 Nit | Boundary | **Hazard**: The hand-off asks `turn_engine` to permit only `world()`, while the referee and seats are also unlisted match hosts (ARCHITECTURAL_DIVERGENCE; adds to REV-017). | Ask in §3.1 for both permissions. | ACCEPTED | The hand-off notes ask the `turn_engine` design to name `ai_gym` as a match host (referee and seats create engines, the referee reads `victory_points()`) and the gym's referee as a native-only reader of `TurnEngine::world()`. |
| REV-087 | 🟢 Nit | Hostile Critic | **Hazard**: An interrupted tournament prints no table, and no command rebuilds one from saved records (INV-9, §2.2.5). | Print each game's line as it ends and say that INV-9 excludes interrupted runs. | ACCEPTED | `play` and `tournament` print each game's line to standard error as the game ends; INV-9 speaks of runs not interrupted from outside; rebuilding a table from saved records is a deferred option of §3.3. |
| REV-088 | 🟢 Nit | Readiness | **Hazard**: The tournament table does not name the baseline, scenario or entry commits, which the versions log needs (§2.2.4, §2.2.5). | Give the table a header with the scenario, baseline commit and each entry's version and commit. | ACCEPTED | `TournamentTable` holds `scenario_id`, `scenario_bundle_hash`, `baseline_commit`, `seeds` and `entries` (name, source, AI version, entry commit); every form of the output starts with this header, and the example shows it. |
| REV-089 | 🟢 Nit | Readiness | **Hazard**: The live checks need a real-pack milestone file that only the later `standard_ai` cut delivers (§4.3.3). | Use a scratch file transcribed from the Standard AI's milestone table and say what becomes of it. | ACCEPTED | The cut delivers `docs/openspec/specs/ai_gym/milestones_draft.toml`, H-1 to H-12 in the format of §2.4 without a `[competence]` table, tier `unit` (loaded against the real pack); the `standard_ai` cut moves it into the harness and owns it; the live checks use it. |
| REV-090 | 🟢 Nit | Readiness | **Hazard**: The Markdown form, `score` notes and the reports of broken runs get no live reading (§4.3.3, §4.1). | Add a live row where an agent reads these outputs, and the `probe` tier for `ai-gym score`. | ACCEPTED | §4.3.3 has the row "The output can be read" (a Markdown tournament, one `score` output and a run with an unbuildable entry and a forfeit, with what was unclear written into the hand-off notes); §4.1 gives `ai-gym score` the `probe` tier. |

#### REV-060: A rename in the AI's report cuts off older versions
* **Scope**: §2.7 adapter and amendment list, §2.6 steps 2 to 4, G-1; follows REV-015.
* **What's Wrong**: The adapter comes from the baseline and only `crates/standard_ai/src` comes from the entry, so one adapter source must compile against every version compared. After a rename of a diagnostic field, `steps` or an error item, no single baseline builds both old and new versions, and the Standard AI's G-11 cannot be measured. Its §2.2.9 promises stability only for `AI_VERSION`, `play_power_turn` and `TurnOptions`, and §2.7 asks for no more.
* **How to Fix**: Add the report and error items the adapter reads to the §2.7 amendment list as part of the stable entry point, with new fields still free, and correct the "one-line change" sentence. Boundary offers a trade-off: depend only on `steps` and the error items and drop the diagnostics, which no check reads.

#### REV-061: A seat that does not start cannot be recorded
* **Scope**: §2.2.1 `ProcessSeat::spawn` and `SeatDescription`, §2.2.2 `play_game` and fault table, §2.2.4 `SelfPlayResult`, §2.3.1 Header.
* **What's Wrong**: `spawn` returns `Err(GymError)` when a seat fails to start, while `play_game` takes two live seats and `describe` cannot fail, so nothing can yield `Start` and nothing is named to build the record. The header describes such a seat by its name alone, but `ai_version`, `scenario_bundle_hash`, `protocol` and `state_hash` are required, as is `SelfPlayResult.ai_version`. "An absent commit is written `unknown`" also conflicts with `Option<String>` under a strict `load_record`.
* **How to Fix**: Take each side as a seat or a fault, or give a constructor for a start-forfeit record. Make the header's description and `SelfPlayResult.ai_version` optional, and state one JSON form for an absent commit.

#### REV-062: The builder does not return the identity file
* **Scope**: §2.2.1 `BuiltSeat` and `ProcessSeat::spawn`, §2.6 step 5.
* **What's Wrong**: `spawn` takes the identity file beside a built seat, but `BuiltSeat` has no such path and the design never names the file. Passing `None` drops both commits, so a built seat looks like a hand-given program and the baseline check does not run.
* **How to Fix**: Add `identity_file: PathBuf` to `BuiltSeat`, or let `spawn` take `&BuiltSeat`, and name the file in §2.6.

#### REV-063: A power with no turn has no defined row
* **Scope**: §2.3.1 Rounds, `PowerRound` and Counts, §2.3.2.
* **What's Wrong**: There is one `PowerRound` per major power per round, read in the power's own turn, with only the two capacity fields optional. The engine skips capitulated powers, and in the last round the later powers never play. Zeros, carried values or no row give different `rounds_at_war`, rear-idle and land-contact results.
* **How to Fix**: Keep rows only for powers that played, or add a "took a turn" flag, and say that measures skip the rest. Say where the start-of-round `ground_strength` of such a power is kept, since the ten-round loss window reads it.

#### REV-064: "At war" is undefined
* **Scope**: §2.3.1 `at_war` and Land contact, §2.3.2, INV-3.
* **What's Wrong**: It selects the rounds for the unspent-capacity and rear-idle shares, `rounds_at_war` and `land_contact`. The `belligerent` flag stays true after every enemy has fallen, while the Standard AI's meaning does not, so the choice can change whether its G-10 and G-12 pass.
* **How to Fix**: Define it in §2.3.1 for the power and for "a nation at war with the power". Readiness proposes that `sim_core::can_attack_or_raid` holds against at least one nation.

#### REV-065: Other terms behind the referee's figures are undefined
* **Scope**: §2.3.1, §2.3.2, §2.4.
* **What's Wrong**: `holds_capital` names no capital hex or holding rule. "A side holds a hex" drives three milestone kinds and `lost_undefended`, while snapshots list both owners and controllers. The side of a neutral-owned victory hex is unstated for `start_side`, `from_side` and `to_side`. "Capacity" never names the engine figure.
* **How to Fix**: Add each to §1.4 with its engine source, and give the three side fields a neutral value.

#### REV-066: Diplomacy counts as an undefended loss
* **Scope**: §2.3.1 Undefended losses and Events, §2.3.2, INV-8.
* **What's Wrong**: A victory hex can change side with no fighting during a seat's own steps. The reviewer traces Riga: the Soviet strategic stage answers a Baltic event with its default, the Baltic states join the Allies, and they have no units yet. By the definition that is a `lost_undefended` event, but no major power controlled the owner and `major_power_id` is not optional.
* **How to Fix**: Count `lost_undefended` only where `from_side` is one playable side and `to_side` the other; a change from a neutral stays a control change. Add the case to the §4.3.1 test.

#### REV-067: Digging in hides idle units
* **Scope**: §2.3.1 Rear-idle ground units, §2.3.2 `rear_idle_units` and `undefended_losses`.
* **What's Wrong**: A unit is idle only when no applied action named it, but the executor's hold fallback entrenches every ready unit below full entrenchment. A forgotten unit therefore counts as employed for its first turns in a place, so a hex can fall while fresh units dig in far behind and the check passes. REV-002 and REV-006 settled who counts and when, not this.
* **How to Fix**: Say that `EntrenchUnit` does not name a unit, and make the idle unit of the §4.3.1 test entrench. The pack's threshold then allows for deliberate garrisons.

#### REV-068: `score_peaks` has no meaning
* **Scope**: §2.4, and H-7 of the Standard AI's design.
* **What's Wrong**: It could mean that the whole game's highest total falls in the window, or only that the percentage is reached somewhere in it.
* **How to Fix**: Define the rounds compared, ties, and a game that ends before or inside the window. One short example milestone would also show how `side` is spelled.

#### REV-069: Conditions with no window are undefined in cut-short games
* **Scope**: §2.4 `never_capitulates`, `side_never_holds` and `victor`.
* **What's Wrong**: The early-ending rule covers only "a condition's round or window". After a forfeit in round 1, "never capitulates" could count as met or not. At a round limit `victor` could use the side ahead, as §2.2.4 does, or be not met.
* **How to Fix**: State each kind's result under `Victory`, `RoundLimitReached`, `Forfeit` and `EngineFailure`, with its note.

#### REV-070: A fault after the victory has no order of precedence
* **Scope**: §2.2.2 steps 7 and 8, the fault table, G-2.
* **What's Wrong**: Only step 5 skips the last exchange. When `end_turn` produces the victor, step 8 still sends `observe` and compares hashes, so a seat that crashes there yields both a victory and a fault. If the forfeit wins, a losing version erases its loss and the pairing becomes invalid.
* **How to Fix**: Once the referee has a victor, send only `stop` and keep the outcome. Say separately whether the exchange before a round-limit stop can forfeit, and add a test.

#### REV-071: The baseline can move during a run
* **Scope**: §2.2.1 `build_seat`, §2.2.4, §2.6 step 2, INV-5.
* **What's Wrong**: The run resolves its baseline once, but `build_seat` takes no baseline and reads the checked-out commit for each serial, slow build. A commit made meanwhile turns every game of a correctly built entry into a `Mismatch` forfeit, and an edit drops only later entries.
* **How to Fix**: Resolve the baseline and check for uncommitted changes once, pass the commit to `build_seat`, and test a commit moved between two builds.

#### REV-072: A child process can outlive the deadline
* **Scope**: §2.5 deadline, §2.2.1 dropping a seat, INV-9, the invariant of REV-029.
* **What's Wrong**: An entry may be a wrapper script. Killing it leaves its child holding the pipes, so a referee that waits for end of file or joins its readers never returns, and the tournament prints no table.
* **How to Fix**: After the deadline the referee never waits on the seat's pipes or readers: end the process group, or abandon the readers once the direct child is reaped. Test with a seat whose child holds the pipes open.

#### REV-073: Tournaments replay games that answer nothing new
* **Scope**: §2.2.4, §2.2.5, G-6, G-8, §3.3.
* **What's Wrong**: The Standard AI needs the new version against each earlier one, but the tool always plays every pair. On eight seeds that is 72 games instead of 40 for three entries and 800 instead of 152 for ten. G-8 covers only two entries, and no command builds a candidate-only table.
* **How to Fix**: Add `--candidate <name>` and `candidate: Option<String>` so that only that entry's pairings and self-play run, and state the cost of the three-entry case in G-8. Reusing saved records is the heavier alternative.

#### REV-074: The output cannot explain a broken game
* **Scope**: §2.2.5 Output; follows REV-036.
* **What's Wrong**: A forfeit shows outcome, kind and code but not the fault message, which is lost without `--record-dir`. A `Mismatch` does not say which of four values differed. `repeatable: false` is not shown, so a timeout under load looks like a fault of the version.
* **How to Fix**: Require the message with its game and side, the failed check and both values for `Mismatch`, and a "may not recur" mark. Add a forfeit line to the example.

#### REV-075: No failures and no checks look alike
* **Scope**: §2.2.4 `SelfPlayResult.competence_failures`, §2.2.5.
* **What's Wrong**: With no milestone file, no `[competence]` table, or checks that do not apply, an empty failure list reads as a pass.
* **How to Fix**: Report how many checks ran, passed and did not apply.

#### REV-076: The JSON output drops results
* **Scope**: §2.2.5 `--milestones` and `--format`, §2.2.3.
* **What's Wrong**: `json` for `play` is "the records", and `GameRecord` holds no history score, so what `--milestones` adds is lost. For `score` no type is named and nothing ties a result to its record file. Agents read these to compare versions.
* **How to Fix**: For `play`, give the record plus an optional `HistoryScore`. For `score`, give file, entry names, seed, outcome, history score and check results.

#### REV-077: An ignored refusal has no outcome
* **Scope**: §2.2.1 Restricted engine, §2.5 `ForbiddenQuery`.
* **What's Wrong**: §2.2.1 says a refused query is a fault, but §2.5 reserves the code for a turn that "ended on" one. A version can discard the error and finish normally, so one implementation would forfeit the turn and another accept it.
* **How to Fix**: Record any refusal in the restricted engine and answer `failed` with `ForbiddenQuery` however the AI's call ends.

#### REV-078: `end_turn` passes through the restricted engine
* **Scope**: §2.2.1, INV-4.
* **What's Wrong**: After `end_turn` on its replica the active power may be the enemy's, whose view then passes the rule. The game still forfeits, but as `HashMismatch`, which hides the cause.
* **How to Fix**: Fix the permitted side at the start of the turn and refuse `end_turn` in the wrapper.

#### REV-079: Two games can share one record file
* **Scope**: §2.2.4 `record_dir`, §2.2.5 name pattern; left by REV-018.
* **What's Wrong**: `a` against `b__c` and `a__b` against `c` both write `a__b__c__1939.json`. The second replaces the first and `unwritten_records` stays empty.
* **How to Fix**: Refuse `__` and a leading or trailing underscore, or separate with a character outside the pattern.

#### REV-080: A path entry escapes the baseline check
* **Scope**: INV-5, §2.2.1 `identity_file`, §2.2.5 `ai-gym build`.
* **What's Wrong**: `ai-gym build` prints a path that is a valid entry, and a path entry has no identity file. INV-5 promises without exception that a seat the gym built on another baseline is refused. A real rule difference still ends the game at the first differing hash.
* **How to Fix**: Use an identity file found beside a program entry, or limit INV-5 to `rev:` entries.

#### REV-081: Grounded wings count as support
* **Scope**: §2.3.1 Attacks and wings, §2.3.2; REV-010.
* **What's Wrong**: The engine drops a supporting wing in a storm at the target or airfield, or when its nation is inactive, but the wing still holds its directive. The statement that weather lowers the measure is then false.
* **How to Fix**: Add "no storm at the target or the wing's airfield, and the wing's nation active" to the definition. This keeps the decision of REV-010.

#### REV-082: Final values may not be readable
* **Scope**: §2.3.1 Result, §2.2.4 `GameLine`.
* **What's Wrong**: Totals and `final_state_hash` are required, but `victory_points()` fails on a poisoned engine and with the strategic stage open, which is the `UnfinishedTurn` case. Only victories have a last-readable rule, and a game whose engine was never created has no values.
* **How to Fix**: Apply the rule to every outcome and make the values optional.

#### REV-083: Events at engine creation are missed
* **Scope**: §2.2.2 reads, INV-8.
* **What's Wrong**: `TurnEngine::new` runs round 1 events and capitulation checks before the first read, and only changes since that read are recorded. It is also unsaid whether starting holders and totals are read before or after, or what happens if creation yields a victor.
* **How to Fix**: Add a read right after creation that credits these to round 1, fixes the starting figures and ends a game already won.

#### REV-084: `land_contact` edge cases are undefined
* **Scope**: §2.3.2 `land_contact`, `CompetenceResult.value`.
* **What's Wrong**: A contact that never follows is a failure, but its `value` is not defined. Neither is the verdict when the game ends before `max_rounds_to_land_contact` has passed.
* **How to Fix**: Give `value: None` for no contact and say whether an unexpired deadline fails.

#### REV-085: C-1 differs and is not listed
* **Scope**: §2.3.2, §2.7 (ARCHITECTURAL_DIVERGENCE).
* **What's Wrong**: C-1 opens "For a power that makes 20 ground attacks or more", which reads as covering its ten-round clause too. The gym applies `ten_round_loss` always.
* **How to Fix**: List C-1 among the amendments, or give the check the same precondition.

#### REV-086: The request to `turn_engine` is incomplete
* **Scope**: §3.1 hand-off notes, §2.1 (ARCHITECTURAL_DIVERGENCE); adds to REV-017.
* **What's Wrong**: The `turn_engine` design §2.7 limits engine creation and `victory_points()` to named match hosts, and `ai_gym` is not one. Only the `world()` change is requested.
* **How to Fix**: Ask for `ai_gym` as a match host (referee and seats) and for its referee as a native-only reader of `world()`.

#### REV-087: Stopping a run loses its table
* **Scope**: INV-9, §2.2.5 `score`.
* **What's Wrong**: The table is printed only at the end, and the 300-second limit is per exchange, so a slow run can far exceed an hour. `score` reports single records only.
* **How to Fix**: Print each game's line to standard error as it ends and say that INV-9 excludes interrupted runs. Rebuilding a table from records can be a deferred option.

#### REV-088: The table does not say what was compared
* **Scope**: §2.2.4 `TournamentTable`, §2.2.5.
* **What's Wrong**: The Standard AI's §2.2.9 asks each versions-log entry to name its baseline, which the table does not hold. An entry given as `v2=rev:<branch>` also hides its commit.
* **How to Fix**: Add a header with scenario identifier and hash, baseline commit and each entry's AI version and commit, printed in all three forms.

#### REV-089: The live checks have no milestone file
* **Scope**: §4.3.3, §3.1.
* **What's Wrong**: `milestones.toml` is delivered by the later `standard_ai` cut, and this cut may not change the harness.
* **How to Fix**: Use a scratch file transcribed from H-1 to H-12, which also proves that the format can express them, and say whether it is handed over or deleted.

#### REV-090: Outputs that people read get no live check
* **Scope**: §4.3.3, §4.1.
* **What's Wrong**: Only a successful tournament table is read live.
* **How to Fix**: Add a row where an agent reads the rendered Markdown, one `score` output, and a run with an unbuildable entry and a forfeit. Add `probe` to `ai-gym score`.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-091 | 🟢 Nit | Boundary | **Hazard**: Free-text seat codes and compiler errors can split forfeit counts or break a table (§2.5, §2.2.5). | [DEFERRED_TO_IMPLEMENTATION] Shorten and escape seat and compiler text in tables and keep `code` a short identifier. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: tables shorten and escape seat and compiler text, JSON keeps the full text, and a `code` that is not a short identifier is recorded as the code `Other`. Follow-up: §2.5 now states the code rule as a contract: a `code` is a short identifier (letters, digits and underscore, at most 64 characters), any other code is recorded as `Other` and the seat's original text is kept in the fault's message. The disposition stays `[DEFERRED_TO_IMPLEMENTATION]` for the shaping of text in tables. |
| REV-092 | 🟢 Nit | Codebase Details | **Hazard**: A binary compiled out entirely on `wasm32` has no `main` and fails the planned build (INV-7, §4.3.1). | [DEFERRED_TO_IMPLEMENTATION] Give the binary a stub `main` on `wasm32`, as `standard-ai-batch` does. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: the binary keeps an empty `main` on `wasm32`, as `standard-ai-batch` does. |
| REV-093 | 🟢 Nit | Comprehension | **Hazard**: The rounding of percentage measures is unstated and matters at a threshold (§2.3.2). | [DEFERRED_TO_IMPLEMENTATION] Pick one integer rounding and test it at a threshold. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: one integer rounding for all percentage measures, with a test at a threshold. |
| REV-094 | 🟢 Nit | Hostile Critic | **Hazard**: A build killed while holding the lock file may block every later build (§2.6). | [DEFERRED_TO_IMPLEMENTATION] Use a lock the operating system releases when its holder dies and say when a build is waiting. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: a lock that the operating system releases when its holder dies, and a message while a build waits. |
| REV-095 | 🟢 Nit | Readiness | **Hazard**: The listed contents of the hand-off notes omit clearing the work directory, which REV-050 assigned to them (§3.1). | [DEFERRED_TO_IMPLEMENTATION] Write it into the notes as REV-050 already requires. | [DEFERRED_TO_IMPLEMENTATION] | Left to the build: the hand-off notes say how to clear the work directory, as REV-050 requires. |

#### REV-091: Seat text reaches tables unshaped
* **Scope**: §2.5 `failed`, §2.2.4 `forfeits`, §2.2.5.
* **What's Wrong**: `code` has no limit below the 64 MiB line and is the key that groups forfeits. A changing detail splits the counts, and a line break or `|` breaks Markdown.
* **How to Fix**: Shorten and escape in tables, keep the full text in JSON, and hold `code` to an identifier form.

#### REV-092: The `wasm32` binary needs a stub
* **Scope**: INV-7, §4.3.1.
* **What's Wrong**: A binary whose whole content is removed fails with E0601.
* **How to Fix**: Make the library empty and the binary `fn main() {}` on `wasm32`.

#### REV-093: Rounding is unstated
* **Scope**: §2.3.2.
* **What's Wrong**: Truncating and rounding to nearest give different verdicts at a threshold.
* **How to Fix**: Choose one and test the boundary.

#### REV-094: The build lock may survive its holder
* **Scope**: §2.6.
* **What's Wrong**: If the file's existence is the lock, one interrupted build blocks all later ones with no explanation.
* **How to Fix**: Use an operating-system lock and print a waiting message.

#### REV-095: Cleanup is missing from the notes' contents
* **Scope**: §3.1, REV-050.
* **What's Wrong**: REV-050 puts clearing the work directory in the hand-off notes, and the per-baseline build directories of REV-031 make disk growth larger.
* **How to Fix**: Include it when writing the notes.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

No iteration 2 finding re-argues a settled decision.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-096 | 🟢 Nit | Conciseness, Comprehension | **Hazard**: The harness paragraph of §2.7 repeats §3.1 word for word, and §2.6 repeats the single-baseline rule. | Keep the paragraph in §3.1 with a pointer from §2.7 and delete the "So a seat is" sentence. | ACCEPTED | The paragraph stays in §3.1, §2.7 points to it, and the "So a seat is" sentence of §2.6 is deleted. |
| REV-097 | 🟢 Nit | Conciseness | **Hazard**: Threshold keys, two defaults and the mismatch refusal are each stated more than once (§2.2, §2.3.2, §2.4). | State each once and point to it. | ACCEPTED | The `[competence]` row of §2.4 points to the check table of §2.3.2 for the threshold keys and alone states the two defaults; other places point to §2.4; the `score` row points to §2.2.3 for the refusal. |
| REV-098 | 🟢 Nit | Conciseness | **Hazard**: The time each figure is read is given in both the referee loop and the record bullets (§2.2.2, §2.3.1). | Let the loop own the timing and delete the repeats. | ACCEPTED | Applied after REV-063: the loop of §2.2.2 owns when each figure is read, and the bullets of §2.3.1 say only what a figure is. |
| REV-099 | 🟢 Nit | Conciseness | **Hazard**: "Complete games only" and the seed margin are repeated in fields and prose (§2.2.4). | State each once under the type table. | ACCEPTED | §2.2.4 says once that a pairing's and a self-play result's counts and margins cover complete games only, forfeit counts apart; the seed margin is defined in §1.4; the prose keeps that a seed with no complete game has no entry and how a seed is won. |
| REV-100 | 🟢 Nit | Comprehension | **Hazard**: The example's first game row contradicts the stated `(allies, axis, seed)` order (§2.2.5). | Reorder or label the example rows. | ACCEPTED | The example rows of §2.2.5 follow `(allies, axis, seed)`. |
| REV-101 | 🟢 Nit | Comprehension | **Hazard**: Step 5 of §2.6 is hard to parse. | Say "the files in `crates/standard_ai` outside `src` that differ from the baseline". | ACCEPTED | Step 5 of §2.6 reads "the files in `crates/standard_ai` outside `src` that differ from the baseline". |

#### REV-096: Text repeated across sections
* **Scope**: Last paragraphs of §2.7 and §3.1, INV-7, §2.6.
* **What's Wrong**: Three sentences appear verbatim in §2.7 and §3.1, and "So a seat is ..." restates §1.4 and INV-5.
* **How to Fix**: Keep §3.1, point to it from §2.7 and delete the sentence. REV-039 named both sections, and a pointer keeps its substance.

#### REV-097: Keys, defaults and the refusal are repeated
* **Scope**: §2.2.2, §2.2.3, §2.2.5, §2.3.2, §2.4.
* **What's Wrong**: The `[competence]` row lists the keys that the check table lists, the defaults 6 and 1 appear three times, and the `score` row restates the refusal of `check_competence`.
* **How to Fix**: Point from §2.4 to the check table, write "default: §2.4" elsewhere and shorten the `score` row.

#### REV-098: Read timing is given twice
* **Scope**: §2.2.2 steps 1, 5 and 7, §2.3.1 bullets.
* **What's Wrong**: Strength, counts, rear-idle units and capacity each have their read time in both places.
* **How to Fix**: Keep the timing in the loop. Apply REV-063 first, since it may add text where the "Counts" bullet now sits.

#### REV-099: Tournament prose repeats the field notes
* **Scope**: §2.2.4.
* **What's Wrong**: "Complete games only" is noted on four fields and again in prose, and the seed margin is defined three times.
* **How to Fix**: Say it once under the table and keep only what is new: a seed with no complete game has no entry, and how a seed is won.

#### REV-100: The example is out of order
* **Scope**: §2.2.5 example.
* **What's Wrong**: Games sort by `(allies, axis, seed)`, so a `v1 v1` row comes before `v2 v1`.
* **How to Fix**: Reorder or label the rows.

#### REV-101: A sentence that is hard to parse
* **Scope**: §2.6 step 5.
* **What's Wrong**: The clause on differing paths nests "outside `src`" and "inside `crates/standard_ai`" around one verb.
* **How to Fix**: "The files in `crates/standard_ai` outside `src` that differ from the baseline."

### Clean Architectural Passes

* 🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module).
* Codebase Details: `AI_VERSION`, `play_power_turn`, `TurnOptions`, the report and error fields, `ReplayStep`, `world()`, `victory_points()` and the capacity read points match the code.
* Boundary: no archetype downgrade and no dependency cycle; the brief's four key capabilities are covered; `Eval Scope: None` is right.
* Zoom-Out: the milestone cities carry victory points, version 1 has every field §2.7 needs, the restricted engine fits the generic entry point and no platform feature supersedes the cut. It did not confirm Cargo's freshness rule against the pinned toolchain's release notes.
* Implementation Readiness: no walking skeleton is needed, status and coverage rows are complete and the offline commands are concrete.
* Hostile Critic: no new fail-open control; the hash comparisons and the fault table hold; `capacity_unspent` is not overwritten by the next power's income.
* Conciseness: no sample code and no sprawling error matrix.

### Remediation Summary

* **Status:** SUCCESS
* **Target Document:** docs/openspec/specs/ai_gym/design.md
* **Target Report:** docs/openspec/specs/ai_gym/goldfish_review_report.md
* **Direct Resolutions Applied:**
  - REV-060: a rename in the AI's report or error items could cut off older versions
  - REV-061: a seat that did not start could not be recorded
  - REV-062: the builder did not return the identity file
  - REV-063: a power with no turn had no defined row
  - REV-064: "at war" was undefined
  - REV-065: hex side, holding, capital and capacity were undefined
  - REV-066: a neutral's hex could count as an undefended loss
  - REV-067: entrenching hid idle units
  - REV-068: `score_peaks` had no meaning
  - REV-069: conditions were undefined in cut-short games
  - REV-070: a fault after the victory could overturn it
  - REV-071: the baseline could move during a run
  - REV-072: a child process could outlive the deadline
  - REV-073: tournaments replayed games that answered nothing new
  - REV-074: the output could not explain a broken game
  - REV-075: "no check failed" and "nothing was checked" looked alike
  - REV-076: the JSON output dropped results
  - REV-077: an ignored refusal had no outcome
  - REV-078: `end_turn` passed through the restricted engine
  - REV-079: two games could share one record file
  - REV-080: a path entry escaped the baseline check
  - REV-081: grounded wings counted as support
  - REV-082: final values might not be readable
  - REV-083: events at engine creation were missed
  - REV-084: `land_contact` edge cases were undefined
  - REV-085: C-1 differed and was not listed for amendment
  - REV-086: the request to `turn_engine` was incomplete
  - REV-087: an interrupted run lost its table
  - REV-088: the table did not say what was compared
  - REV-089: the live checks had no milestone file
  - REV-090: outputs that people read had no live check
  - REV-096: text was repeated across sections
  - REV-097: keys, defaults and a refusal were repeated
  - REV-098: read timing was given twice
  - REV-099: tournament prose repeated the field notes
  - REV-100: the example was out of order
  - REV-101: one sentence was hard to parse
  - REV-091 to REV-095: deferred to implementation; only REV-091 also added a contract to §2.5 (the form of a fault `code`)
* **Downstream Ripples Reconciled:**
  - §2.4: the `RoundLimitReached` row now says that `capitulates` is judged on the rounds played. It was the one kind with no stated result there, against the invariant of REV-069.
  - §2.4: the rule headed "Games that did not run to a victor" also covers `Victory`. It is now headed "How each outcome is judged", and its one reference follows.
  - Iteration 2 introduction: "open for triage" is replaced by the closing counts.
  - Checked with no change needed: all 42 rows have a disposition and a resolution; section references in the design resolve; signatures and field names agree between sections; §4.1 and §4.2 match what Sections 1 to 3 promise.
* **Escalated Conflicts:**
  - None that needs a decision.
  - Not edited (read-only in this turn): the `ai_gym` entry of `architecture_brief.md` lists the calls into `standard_ai` without the error of a failed turn (§2.7), and describes tournaments without the candidate option (REV-073).
  - Pending in the `standard_ai` cut: its design does not yet carry the amendments that §2.7 asks for (the added stable-entry items, G-11, G-12, C-1, C-3, C-4, C-5), and its §2.2.7 does not yet add the gym to the harness (§3.1).
* **Error Details:**
  - None
