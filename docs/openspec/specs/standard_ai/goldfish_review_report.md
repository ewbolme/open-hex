---
sdd_spec_id: SPEC-standard_ai
sdd_review_verdict: BLOCKED
sdd_iteration: 1
review_dispatch: "batch; peak 4/4; eligible 7; delivery"
sdd_timestamp: '2026-12-31'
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

# Goldfish Review Swarm Report: Heuristic Strategic AI and Native Match Runner (`standard_ai`)

## Executive Summary

**Verdict: BLOCKED.** 46 findings: 3 Blockers, 19 Majors, 24 Nits.

The three blockers:

1. **REV-001:** carried-forward standing orders freeze every theatre's posture after the first turn.
2. **REV-002:** goal G-4 asks the USA for a ground attack that the design's own scope rules out.
3. **REV-003:** the production rule needs starting forces that no planner can read.

Choices for the author, where reviewers proposed different fixes: REV-001, REV-002, REV-004 with REV-011, REV-005 and REV-007.

* `🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)`
* **ReviewDispatch:** `batch; peak 4/4; eligible 7; delivery`. The four heavy reviewers were requested on `opus` at `medium` effort; no substitution was reported.
* **Context read by the synthesizer:** the design, and lines 1-120 and 480-574 of `architecture_brief.md` (the file exceeds the single-read limit). `architecture_triage_log.md` does not exist, and there is no earlier report for this cut.
* **Evidence limits:** claims about source code and pack data are as the reviewers reported them; the synthesizer did not re-check them. Nothing was built or run.

## Executive Triage Table

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-001 | 🔴 Blocker | Zoom-Out, Boundary, Hostile Critic, Implementation Readiness | **Posture latch**: A carried posture overrides the situation table and the runner carries every turn's summary forward, so theatres keep their first posture and powers that start at peace never attack. | Let only High Command orders bind posture, for a limited time, and have the runner's own turns re-plan it. | | |
| REV-002 | 🔴 Blocker | Zoom-Out, Codebase Details, Hostile Critic, Implementation Readiness | **Unmeetable goal**: G-4 requires a ground attack from every power at war for 10 rounds, but the USA's units are across an ocean and the AI carries nothing by sea. | Limit the ground-attack clause to powers with a land route to a hostile hex. | | |
| REV-003 | 🔴 Blocker | Codebase Details | **Unimplementable rule**: Production rule 3 needs each power's force-class shares at scenario start, which no planner input can read. | Use named tuning shares, or add the starting shares to `PlannerInput` and say who fills them. | | |
| REV-004 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Hostile Critic, Implementation Readiness | **Priority contract**: Theatre `priority` has no assignment rule, upper bound or tie order, while the TypeScript consumer accepts only 1 to 5 and most powers have more than five theatres. | Bound `priority` to 1..=5 with ties allowed, state the ranking rule and break ties by command-node order. | | |
| REV-005 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Hostile Critic | **Missing output**: `plan_theater` needs `national_focus`, but `StrategicTurnPlan` never returns it, so an outside caller cannot supply it. | Return `national_focus` as a typed field and say how a caller holding only standing orders rebuilds it. | | |
| REV-006 | 🟡 Major | Comprehension, Hostile Critic | **Turn sequence**: The design does not fix when directives, focus and summary are computed, and computing them before candidates apply leaves them describing peace after a decision declares war. | Add a numbered `play_power_turn` sequence that derives them after strategic actions are committed. | | |
| REV-007 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Implementation Readiness | **Second game loop**: The 3-round hash must match on `wasm32`, but `run_match` is native only, so that check needs a copy of the loop that can drift. | Compile `run_match` on all targets and gate only `run_batch`, its threads and the tool. | | |
| REV-008 | 🟡 Major | Zoom-Out, Hostile Critic | **Stalled advances**: The executor skips waypoints on friendly ground and guides only 16 hexes, so units can stop for good at coasts or neutral borders. | Have the theatre planner compute the land route and issue one nearby intermediate objective each turn. | | |
| REV-009 | 🟡 Major | Codebase Details | **No backing data**: Unit types carry no unlock date or age, so "the newest unlocked unit type" cannot be computed. | Choose by a computable rule, such as the costliest affordable type with ties by `UnitTypeId`. | | |
| REV-010 | 🟡 Major | Codebase Details | **Missions never start**: The executor rejects escort and raid missions for a task force away from the route, and the design has no approach step. | Move a distant task force toward the route first and assign the mission once it is in range. | | |
| REV-011 | 🟡 Major | Boundary, Hostile Critic | **Optional hint blocks the fallback**: A prior summary over a cap is refused outright, so valid model-written orders can make the fallback turn fail. | Treat an unusable summary or entry as absent and read only theatre, posture and bounded priority from it. | | |
| REV-012 | 🟡 Major | Boundary, Comprehension | **Cap overflow**: Per-field limits allow far more than the 16,384-byte total, `fallback_reason` is uncapped and no truncation rule exists. | Define a deterministic truncation order and cap `fallback_reason`. | | |
| REV-013 | 🟡 Major | Hostile Critic | **Turn left stuck**: An error after the strategic stage is entered can leave the engine where `end_turn` is refused, with no recovery stated. | Check all options before the first engine change and leave the stage on every live-session error, or document recovery. | | |
| REV-014 | 🟡 Major | Boundary | **Unbacked fog guarantee**: `SimulationEngine` still exposes enemy views and the full-state hash, so a signature check cannot show the turn player reads only its own side. | List the trait methods the turn player may call and verify with a wrapper engine and a canary test. | | |
| REV-015 | 🟡 Major | Codebase Details, Comprehension | **Cannot compile**: The blanket `serde` rule covers types that hold data with no serialized form, in crates INV-10 forbids changing. | Exempt `PlannerInput` and `MatchJob`, and skip `steps_applied`. | | |
| REV-016 | 🟡 Major | Comprehension, Codebase Details | **Contradiction**: §2.2 says every public function returns `Result`, but `run_match` returns a bare `MatchSummary`. | Name `run_match` as the exception that reports failure in its outcome. | | |
| REV-017 | 🟡 Major | Comprehension | **Operator output**: The default text format does not say what a game line, failure or replay mismatch tells the operator, or how `--rounds` appears. | List the facts each line must carry and show one example. | | |
| REV-018 | 🟡 Major | Implementation Readiness | **Verification gap**: No listed test command enables feature `cli`, so the tool is never tested while verification passes. | Add a `cargo test -p standard_ai --features cli` command. | | |
| REV-019 | 🟡 Major | Implementation Readiness | **Unmeasured goal**: G-7 sets per-turn time limits, but no output, command or deliverable measures them. | Add a timing probe outside the deterministic summaries, with native and `wasm32` commands. | | |
| REV-020 | 🟡 Major | Hostile Critic | **Unproven budget**: The main turn cost sits in upstream code this cut may not change, and no response to missing G-7 is stated. | Measure an action-and-projection budget early and say what happens on a miss. | | |
| REV-021 | 🟡 Major | Zoom-Out | **Advisory on pin (unverified)**: The workspace `serde_json` pin the tool would use is reported as affected by a December 2026 advisory. | Confirm at the primary source and, if it holds, record the version bump for the integration branch. | | |
| REV-022 | 🟢 Nit | Comprehension, Boundary, Conciseness | **ARCHITECTURAL_DIVERGENCE**: The brief lists factory builds for this cut, but no rule builds a military factory and §3.3 does not defer it. | Add a §3.3 row with a reason, or add the rule. | | |
| REV-023 | 🟢 Nit | Comprehension | **No owning theatre**: Sea and garrison duties are worded per power or hex while planning runs per theatre, so two theatres could take one duty. | State which theatre owns each convoy route and victory hex. | | |
| REV-024 | 🟢 Nit | Comprehension | **Ambiguous ratio**: "Own strength" names no set of units, and a ratio of exactly 1.5 matches two postures. | Name the units counted and make the bands half-open. | | |
| REV-025 | 🟢 Nit | Comprehension | **Undefined term**: "Within reach" is not defined for hostile convoy routes. | Define reach for a route. | | |
| REV-026 | 🟢 Nit | Comprehension, Hostile Critic | **Seed list edges**: Duplicate seeds, descending ranges and huge ranges have no stated result. | Cap the job count before expanding ranges and exit 2 naming the bad entry. | | |
| REV-027 | 🟢 Nit | Comprehension | **Failure record**: `Failed` requires a turn and power that some failures lack, and a failed game's counters are undefined. | Make those fields optional or define their values. | | |
| REV-028 | 🟢 Nit | Hostile Critic | **Starved rules**: A long production queue could fill the 64-candidate cap and silently drop research and later rules. | Give production its own sub-cap and report what was cut. | | |
| REV-029 | 🟢 Nit | Comprehension | **Unspecified field**: Nothing says what goes into `constraints`. | State its content, or that it is empty. | | |
| REV-030 | 🟢 Nit | Implementation Readiness | **Unpinned stop state**: `round_limit` does not say whether the hash is taken before or after the last round's `end_turn`. | Define the stopping state. | | |
| REV-031 | 🟢 Nit | Zoom-Out | **No time budget**: The mandatory full-game test command could take more than 80 minutes per pass. | Reuse one batch pass across goals and state a total budget. | | |

#### REV-001: Carried-forward orders freeze every theatre's posture

* **Scope**: §2.2.5 `run_match` hand-off, §2.3.2 posture override, §2.4 "Carrying forward", G-2, G-4.
* **What's Wrong**: Every summary has one entry per theatre, so the posture table is used only on a power's first turn. Reviewers report that Italy, the USA and the USSR start non-belligerent, so they record `Hold` and keep it after entering the war, and the executor never attacks under `Hold`. Powers already at war can never move between offence and defence. G-2 would not catch this because the round-limit victory still names a winner. Consecutive language-model fallback turns have the same latch.
* **How to Fix**: Limit what prior orders may override, for example only summaries with `source: high_command` (or a carried chain that began there), for a stated number of rounds, with any change of war status forcing a fresh posture. Say whether posture or situation selects the ground objectives when they disagree, and which `source` the runner's summaries carry. Add a test in which a power goes from peace to war with its summary passed along and then attacks. Alternative: `run_match` passes no prior orders, which is simpler but drops the §2.2.5 hand-off.

#### REV-002: G-4 cannot be met for the USA

* **Scope**: G-4, §2.3.1 rule 3, §2.3.2 "Sea", §3.3 "Sea transport and landings".
* **What's Wrong**: Reviewers report that all US ground units start in the American coast block, no event spawns US units elsewhere, and the USA enters the war on 11 December 1941, about round 61 of 150. §3.3 itself says the USA does not reach the continent without sea transport. A recorded-seed game that runs about ten rounds past US entry fails G-4 on correct code. No game was simulated.
* **How to Fix**: Apply the ground-attack clause only to powers with a land-connected hostile hex for 10 rounds or more, or exempt the USA by name. Keep the production and research clauses for all powers, and optionally measure the USA by convoy or air missions. Alternative: bring minimal sea transport into scope, which is much larger and reverses a §3.3 deferral.

#### REV-003: Production rule needs unreadable starting forces

* **Scope**: §2.3.1 rule 3, §2.2.1 `PlannerInput`, INV-1, INV-10.
* **What's Wrong**: `PlannerInput` holds the view, static scenario, role topology, ids, seed and prior orders. The reviewer reports that the starting order of battle is held in a crate-private setup type with no public accessor (`crates/sim_core/src/static_scenario.rs`). The view shows current forces only, INV-1 forbids remembered planner state, and INV-10 forbids adding an accessor.
* **How to Fix**: Use named *(tuning)* ground, naval and air target shares. Otherwise add a `PlannerInput` field and say who fills it, including `wasm_bridge` joining a game in progress.

#### REV-004: Theatre priority is unbounded and unassigned

* **Scope**: §2.2.2 `TheaterDirective.priority`, §2.3.2, §2.4, G-6, INV-7.
* **What's Wrong**: §2.4 promises a shape the orchestrator can store without conversion, but `validateTheaterDirectivesStructure` rejects any priority outside 1..=5 (`memory_validation.ts` line 339). Reviewers report 6 to 8 theatres for most powers, so ranking 1 to N makes fallback summaries fail validation. No rule says how priority is computed, although it sets execution order and so changes results.
* **How to Fix**: Bound it to 1..=5 in §2.2.2 and §2.4. State the ranking rule, how carried and fresh values merge, the direction of the scale, its conversion to the executor's priority, and that equal values execute in command-node order. Check a summary for an eight-theatre power against the consumer's rules. Reviewers differ on out-of-range prior values: refuse them as `InvalidStandingOrders`, or ignore them (see REV-011).

#### REV-005: `national_focus` has no public source

* **Scope**: §2.2.2, §2.2.3, §2.3.2, the `wasm_bridge` fallback seam.
* **What's Wrong**: `StrategicTurnPlan` carries only a `main_effort` flag, and the target hex appears only in English text. The existing single-theatre fallback method supplies only a standing-order snapshot. A bridge would have to parse prose, repeat the targeting logic or pass `None`, so its plans would differ from `play_power_turn`.
* **How to Fix**: Add `national_focus: Option<HexCoord>` to `StrategicTurnPlan` and say which function computes it and breaks ties. Define the `None` case, including where an air wing with no target goes. Provide a public function that derives a directive and focus from `PlannerInput` and standing orders, used by `play_power_turn` too, and map each fallback method to its function. Alternative: `plan_theater` derives the focus itself.

#### REV-006: The order of work inside a power turn is not stated

* **Scope**: §2.2.2, §2.2.4, §2.4.
* **What's Wrong**: `plan_strategic_turn` returns candidates and directives together, before any candidate is applied. A reviewer reports that two decision defaults declare war, so that turn's directives and summary would still describe peace. It is also unstated whether theatre plans are built up front or just before each executor call, and how `objectives_summary` is written before `plan_theater` runs. Each reading gives a different step log and recorded hash.
* **How to Fix**: Add a numbered sequence: which view each planner reads, when directives and summary are fixed, whether the view is re-read between theatres, and one shared target-selection routine. Deriving directives after strategic actions commit may change the planner's public contract.

#### REV-007: The `wasm32` hash check has no game loop to run

* **Scope**: §2.2.5, §2.2.7, INV-9, G-3.
* **What's Wrong**: The harness function and `run_match` are native only, so the `wasm32` test would rewrite turn order, standing-order hand-over and the round limit. Any difference changes the hash, and the parity test then compares two drivers. The brief gates only the multi-core batch driver to native builds.
* **How to Fix**: Compile `run_match` and its types on every target, use `round_limit: Some(3)` on both, and amend INV-9. Alternative: keep the gate and state that both targets run one shared test loop over `play_power_turn` and `end_turn`, loading the embedded pack.

#### REV-008: Long advances can stall permanently

* **Scope**: §2.3.2 "no hostile hex in reach", §3.3 `ReassignCommand` deferral, G-4.
* **What's Wrong**: Reviewers report that the executor skips waypoints on friendly-access ground and steers for the first foreign one, and that strategic guidance covers 16 hexes. Beyond that, a unit only takes steps that reduce straight-line distance, so a bay or neutral border stops it. §3.3 defers moving units between theatres on the premise that theatres follow the enemy by advancing.
* **How to Fix**: The planner computes the land route and each turn issues one intermediate objective within the guidance radius, of a kind the executor honours in friendly territory. Test a target more than 16 hexes away around a concave coast.

#### REV-009: "Newest unlocked unit type" cannot be computed

* **Scope**: §2.3.1 rule 3.
* **What's Wrong**: The reviewer reports that unit type definitions carry only an optional technology track that raises tiers, and production is not gated on technology. No field says which type is newer.
* **How to Fix**: Pick the affordable type of the class with the highest `ic_cost` (ties by `UnitTypeId`), or rank by effective statistics.

#### REV-010: Escort and raid missions ignore the proximity requirement

* **Scope**: §2.3.2 "Sea".
* **What's Wrong**: The reviewer reports that a `Raid` or `Escort` mission is rejected unless the task force is in or next to a sea zone of the route (`validation/naval.rs` lines 383-406), and a newly assembled task force has no id until a later turn. A distant fleet would be refused every turn and never arrive.
* **How to Fix**: Give an out-of-range task force `PatrolOrMove` toward the nearest route zone, assign the convoy mission only in range, and give a new task force its first order next turn.

#### REV-011: A bad prior summary can block the fallback turn

* **Scope**: §2.4 refusal rule, §2.5 `InvalidStandingOrders`, §2.8, CINV-4.
* **What's Wrong**: Valid upstream snapshots can exceed these caps: upstream counts constraint length in characters while §2.4 counts bytes, and eight full-length theatres exceed 16,384 bytes. §2.4 does not say whether the total applies to input, whether `high_command` is accepted, or what duplicate or unknown theatre entries do. §2.8 does not list this model-written input as untrusted. The texts are rewritten anyway, so refusal gains nothing.
* **How to Fix**: Validate options before the first engine change. Accept all three `source` values, drop unknown or duplicate entries, plan affected theatres afresh, and record what was ignored in the report. Reviewers differ on a summary for another power or side: one keeps the refusal, one treats it as absent.

#### REV-012: Summary output can exceed its own cap

* **Scope**: §2.4 caps, INV-7.
* **What's Wrong**: Thirty-two entries at the per-field limits far exceed 16,384 bytes, `fallback_reason` is copied without a limit, and no rule says what is shortened.
* **How to Fix**: Give a deterministic truncation order for the total and a cap for `fallback_reason`.

#### REV-013: An error can strand the turn mid-stage

* **Scope**: §2.2.4 rules, §2.5, CINV-4.
* **What's Wrong**: Refusal of prior orders, `IntegerOverflow` or another non-poisoning error raised during the strategic stage can return with the engine in `Stage2Strategic`, where `end_turn` is rejected. `StandardAiError` does not report the stage.
* **How to Fix**: Check all options before the first engine change. Leave the strategic stage on every error from a live session, or document the caller's recovery. Add fault-injection tests that finish with a successful `end_turn`.

#### REV-014: The fog-of-war guarantee is not backed by its mechanism

* **Scope**: INV-4, G-5, §2.2.4, §2.8, CINV-2.
* **What's Wrong**: `SimulationEngine` still offers per-side views for either active side, side logs, the full-state hash and, after victory, the observer view. A turn player that read them would pass the signature check, and no canary test is planned.
* **How to Fix**: List the allowed methods in INV-4 and forbid the side-parameter, observer and hash methods for decisions, allowing for the executor's own hash use. Test with a wrapper engine that fails on a forbidden call, and with a canary in which unspotted enemy changes leave plans and summary unchanged.

#### REV-015: The blanket `serde` rule cannot compile

* **Scope**: §2.2 opening paragraph, `PlannerInput`, `MatchJob`, `StandardAiError`.
* **What's Wrong**: The reviewer reports that `StaticScenario` derives no serialization and the workspace `serde` lacks `rc`. `StandardAiError.steps_applied` holds `ReplayStep`, and the stated exception covers only `steps` fields of reports and summaries.
* **How to Fix**: Exempt `PlannerInput` and `MatchJob`, and mark `steps_applied` as skipped.

#### REV-016: `run_match` contradicts the `Result` rule

* **Scope**: §2.2 opening paragraph, §2.2.5.
* **What's Wrong**: The opening rule and the declared signature cannot both be satisfied.
* **How to Fix**: State that `run_match` is the exception and reports failure as `MatchOutcome::Failed`.

#### REV-017: Text output content is not specified

* **Scope**: §2.2.6 `--format text`, `--rounds`, exit code 1.
* **What's Wrong**: The operator may not learn which seed failed, why, in which round, or that a replay did not match. "One line per game" also leaves no stated place for round digests.
* **How to Fix**: List what a game line, failed-game line, replay-mismatch line and closing line must say, show one example, and say how `--rounds` renders.

#### REV-018: The command-line tool is never tested

* **Scope**: §4.3.1, §2.2.6, §4.1 row `standard-ai-batch`.
* **What's Wrong**: No test command enables `cli`; only the clippy command uses all features, and it runs no tests.
* **How to Fix**: Add `cargo test -p standard_ai --features cli --no-fail-fast` and name the release invocation, with `--features cli`, used in §4.3.3.

#### REV-019: Nothing measures the per-turn limits in G-7

* **Scope**: G-7, §2.2.5, §4.1, §4.3.3.
* **What's Wrong**: Summaries carry no timings, so wall-clocking the tool gives only whole-game time. The runner is absent on `wasm32`, no command is named and no build profile is set for `wasm32`.
* **How to Fix**: Add a deliverable row for a timing probe, with its native and `wasm32` commands, build profiles and sampled rounds.

#### REV-020: G-7 has no cost basis or response to a miss

* **Scope**: G-7, INV-10, §4.3.3.
* **What's Wrong**: The reviewer reports that each committed action clears the cached view and one view costs about 12 ms on `wasm32`, so projection alone fills the 2 s median at about 166 actions. The pack starts with 426 ground units and 82 air wings across six powers. This does not prove the goal fails, but the margin is small.
* **How to Fix**: State a per-turn budget in committed actions and view projections and measure it on the largest wartime power early. On a miss, use a deterministic action cap (never a clock), an approved upstream change, or a revised goal.

#### REV-021: Reported advisory on the `serde_json` pin

* **Scope**: §2.7, §2.2.6, root `Cargo.toml`.
* **What's Wrong**: The reviewer reports RUSTSEC-2026-0649, fixed in 1.0.157, against the 1.0.154 requirement; it concerns the `raw_value` feature, reported off. A second advisory, RUSTSEC-2026-0650, reportedly covers a wider range. The reviewer saw search summaries only.
* **How to Fix**: Confirm both at the primary source, say whether the second matters for a tool that only writes JSON, and record any bump for the integration branch. This asks for no CI advisory gate, which the brief defers.

#### REV-022: Military factory construction is silently absent

* **Scope**: §2.3.1, §3.3; brief cut `standard_ai` Data Boundaries.
* **What's Wrong**: The engine has a build-military-factory action and the brief lists factory builds, but the design only converts civilian factories and develops deposits.
* **How to Fix**: Defer it in §3.3 with a reason and revisit trigger, or add the behaviour.

#### REV-023: Per-power duties have no owning theatre

* **Scope**: §2.3.2 garrisons and "Sea", §2.2.3.
* **What's Wrong**: Nothing assigns a convoy route or a city to one theatre. The reviewer would raise this to Major if the executor allows duplicate assignment; no lens checked that.
* **How to Fix**: Give an assignment rule for each route and victory hex.

#### REV-024: Strength ratio is ambiguous

* **Scope**: §2.3.2 posture table.
* **What's Wrong**: "Own strength" could mean all units, free units or units in reach, and 1.5 falls in both `Offensive` and `Balanced`.
* **How to Fix**: Name the population and use half-open bands.

#### REV-025: "Within reach" is undefined for routes

* **Scope**: §2.3.2 "Sea".
* **What's Wrong**: The raid rule applies to hostile routes "within reach" with no distance or measure.
* **How to Fix**: Define it.

#### REV-026: Seed list edge cases

* **Scope**: §2.2.6 `--seeds`, exit codes, §2.2.5 `run_batch`.
* **What's Wrong**: A repeated seed could exit 2 or be merged, a descending range is undefined, and a typing error can expand to billions of jobs.
* **How to Fix**: Set a maximum job count checked before expansion, and exit 2 for duplicates, descending ranges and oversize lists, naming the entry.

#### REV-027: Failed-match record has gaps

* **Scope**: §2.2.5 `MatchOutcome::Failed`, `MatchSummary`.
* **What's Wrong**: `ReplayMismatch`, `GameDidNotEnd` and construction failures have no clear turn or power, and the failing turn's counts are lost with its report.
* **How to Fix**: Make the fields optional or define values, and say what counters a failed summary holds.

#### REV-028: The candidate cap can drop whole rules

* **Scope**: §2.2.2, §2.3.1, G-4.
* **What's Wrong**: Production precedes research, industry and refit, and a large empty queue could use up the cap. The reviewer did not check whether the pack's capacity reaches this.
* **How to Fix**: Sub-cap production or reserve slots, and report the number of candidates cut.

#### REV-029: `constraints` content is not stated

* **Scope**: §2.4.
* **What's Wrong**: The field has size caps but no content rule.
* **How to Fix**: Say what it holds, or that the Standard AI leaves it empty.

#### REV-030: Stop state for `round_limit`

* **Scope**: §2.2.5, §2.2.7.
* **What's Wrong**: "Stop after this round" does not fix the state the recorded hash captures.
* **How to Fix**: For example, stop after the `end_turn` that closes the round.

#### REV-031: Full-game verification has no time budget

* **Scope**: §4.3.1 `ai_full_game`, G-3, G-7.
* **What's Wrong**: Eight seeds at the G-7 limit take up to 80 minutes on one thread, before repeats and replays, and the command runs on every verification.
* **How to Fix**: Play the eight seeds once through `run_batch` with `verify_replay` and reuse the results for G-2 and G-4. Compare repeats and worker counts on fewer seeds or rounds.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-032 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Dependency list**: §2.7 omits `serde_json` and the workspace crates, and the harness's `wasm32` dev-dependencies are not listed. | List dependencies with their target and feature gating. | | |
| REV-033 | 🟢 Nit | Comprehension | **[DEFERRED_TO_IMPLEMENTATION] Harness function**: The new harness function has no name or signature. | Name it during the build. | | |
| REV-034 | 🟢 Nit | Boundary | **[DEFERRED_TO_IMPLEMENTATION] Pack loader**: The design does not say the tool loads packs through the validating loader. | Use the `scenario_schema` loader. | | |
| REV-035 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Source of `scenario_id`**: Pack metadata has no such field. | Read `StaticScenario::meta().scenario_id`. | | |
| REV-036 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Coverage signal**: The raw-material coverage field is unnamed and reads 0 before the first economy pass. | Use `last_ic_headroom_bps` and decide the starting case. | | |
| REV-037 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Hash update rule**: The `recorded.rs` module doc would wrongly say the new hash changes only with the pack. | Give the AI-game hash its own update rule. | | |
| REV-038 | 🟢 Nit | Hostile Critic | **[DEFERRED_TO_IMPLEMENTATION] Silent batch**: Nothing is printed until every game finishes, so an interrupted batch loses all results. | Optionally report each finished game on standard error. | | |

#### REV-032: Dependency declarations are incomplete

* **Scope**: §2.7, §2.2.7, harness `Cargo.toml`.
* **What's Wrong**: The tool's JSON output needs `serde_json`. The crate also uses `turn_engine`, `tactical_executor`, `sim_core`, `fog_of_war` and a scenario loader. The harness needs `standard_ai`, `turn_engine`, `fog_of_war` and the loader available to `wasm32` tests.
* **How to Fix**: List them and mark which are native-only or behind `cli`.

#### REV-033: Harness function signature

* **Scope**: §2.2.7.
* **What's Wrong**: The function is described but not named.
* **How to Fix**: Choose the name and signature in the build.

#### REV-034: Scenario loading path

* **Scope**: §2.2.6, §2.8.
* **What's Wrong**: The trust boundary names the path the tool reads but not what validates it.
* **How to Fix**: Load only through `scenario_schema`, under the brief's trusted-mods scope.

#### REV-035: `scenario_id` is not in pack metadata

* **Scope**: §2.2.6.
* **What's Wrong**: "From its metadata" points a reader at `PackMetadata`, which lacks the field.
* **How to Fix**: Name `StaticScenario::meta().scenario_id`.

#### REV-036: Raw-material coverage field

* **Scope**: §2.3.1 rule 5.
* **What's Wrong**: The reviewer reports `PowerEconomyView.last_ic_headroom_bps == 10_000` is the condition, and its starting value of 0 would take the "coverage was short" branch.
* **How to Fix**: Name the field and state the first-turn behaviour.

#### REV-037: Update rule in `recorded.rs`

* **Scope**: `crates/europe_atlantic_harness/src/recorded.rs`.
* **What's Wrong**: The AI-game hash also changes with AI tuning and engine rules.
* **How to Fix**: Document that separately in the module doc.

#### REV-038: No batch progress output

* **Scope**: §2.2.6.
* **What's Wrong**: Summaries are held until all workers finish.
* **How to Fix**: Print per-game completion to standard error if the build finds it useful.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-039 | 🟢 Nit | Zoom-Out | **Reopens CINV-1 / RSK-122**: Asks to drop the planner's random stream, which the brief requires as an isolated stream. | No change, since INV-3 already cites RSK-122. | | |

#### REV-039: Request to drop the AI random stream

* **Scope**: INV-3, §2.2.1 `match_seed`, §2.3.2 main-effort tie.
* **What's Wrong**: The reviewer notes that only one tie-break draws from the stream. The stream and its key are a settled data boundary of this cut in the brief.
* **How to Fix**: Nothing to change.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-040 | 🟢 Nit | Comprehension | **Tie-break wording**: "Fixed order first, then a random draw" reads as if no tie could remain to draw. | Say that a rule naming a draw uses it instead of the fixed order. | | |
| REV-041 | 🟢 Nit | Comprehension | **CLI spellings**: `--rounds` reads like a count, and `1939..1946` is inclusive unlike Rust's `..`. | Consider clearer spellings, or keep "inclusive" in the help text. | | |
| REV-042 | 🟢 Nit | Comprehension | **Tag source**: `CINV` and `RSK` tags are used without naming the document that defines them. | Add the brief to §1.4. | | |
| REV-043 | 🟢 Nit | Implementation Readiness | **Tier mismatch**: INV-9 says "compile and run" but its tier is only `linter`. | Set `unit` and `linter`. | | |
| REV-044 | 🟢 Nit | Conciseness | **Redundant column**: The policy column in §4.2 is fully determined by the tier column. | Shorten only if the structure check allows it. | | |
| REV-045 | 🟢 Nit | Conciseness | **Restated rules**: Several goals, INV-5 and §2.8 repeat other invariants and rules. | Replace repeats with ID references and keep all IDs. | | |
| REV-046 | 🟢 Nit | Conciseness | **Repeated narrative**: The paragraph under the diagram, the stage table rows and one §3 note repeat themselves. | State each once. | | |

#### REV-040: Tie-break wording

* **Scope**: §2.3 opening, §2.3.2 main effort.
* **What's Wrong**: The two tie-break clauses can be read as conflicting.
* **How to Fix**: State that a named draw replaces the fixed order.

#### REV-041: CLI spellings

* **Scope**: §2.2.6.
* **What's Wrong**: `--rounds` sits beside `--round-limit <n>`, and the range syntax differs from Rust's meaning.
* **How to Fix**: For example `--round-digests` and `1939..=1946`.

#### REV-042: Tag source

* **Scope**: §1.4, §2.6.
* **What's Wrong**: A reader cannot look the tags up from the references list.
* **How to Fix**: List `architecture_brief.md` with one line on both tag families.

#### REV-043: INV-9 verification tier

* **Scope**: §4.2.
* **What's Wrong**: §4.3.1 already runs a `wasm32` test for the run half.
* **How to Fix**: List both tiers.

#### REV-044: Redundant coverage column

* **Scope**: §4.2.
* **What's Wrong**: Eighteen rows carry three distinct value pairs. The reviewer did not check whether the template requires the column.
* **How to Fix**: Keep the table unless the structure check allows a shorter form.

#### REV-045: Restated rules

* **Scope**: G-3, G-5, G-6, INV-5, §2.8.
* **What's Wrong**: The same requirement is written twice in several places.
* **How to Fix**: Point to the invariant ID, keeping `steps_applied` recovery and the rule that validation does not prove the session is alive.

#### REV-046: Repeated narrative

* **Scope**: §2.1, §2.2.4, §3.1 and §3.2.
* **What's Wrong**: The stage rows share one sentence, and the staff-cycle ownership note appears twice.
* **How to Fix**: State the common sequence once and list only differences.

## Clean Architectural Passes

* **Operability:** `🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)`.
* **Layering and reuse (Zoom-Out, Boundary):** the planner, turn player and runner layers are sound and reuse `tactical_executor` and `turn_engine`; no dependency cycle; Tier 1 and Tier 2 use matches the `turn_engine` design.
* **Determinism (Boundary):** batch sorting (RSK-025) and random-stream keying (RSK-122) are covered, and the 2^32 step offset separates planner draws from executor draws.
* **Grounding (Codebase Details, Zoom-Out):** the named paths that should exist do exist, the engine, executor, replay and random-stream names match the code, and the Rust version matches `rust-toolchain.toml`.
* **Scope (Boundary):** moving the mocked staff-cycle run to `web_client` matches the scenario design.
* **Readiness (Implementation Readiness):** no walking skeleton is required for a module, the implementation status is present and an eval scope of `None` is appropriate.
* **Text economy (Conciseness):** no Blocker or Major bloat, and no embedded code blocks.
