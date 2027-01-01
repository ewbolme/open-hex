---
sdd_spec_id: SPEC-standard_ai
sdd_review_verdict: PASSED
sdd_iteration: 2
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
| REV-001 | 🔴 Blocker | Zoom-Out, Boundary, Hostile Critic, Implementation Readiness | **Posture latch**: A carried posture overrides the situation table and the runner carries every turn's summary forward, so theatres keep their first posture and powers that start at peace never attack. | Let only High Command orders bind posture, for a limited time, and have the runner's own turns re-plan it. | ACCEPTED (MODIFIED) | Change §2.4 and §2.3.2 so that only High Command orders bind, and only for a short time. A prior summary binds a theatre's posture and priority only when its `source` is `high_command` and the current round is at most 3 rounds (tuning) after its `turn`. Any other prior summary (source `carried_forward` or `fallback_synthesized`, older, or for another power) is treated as absent: the theatre is planned from the situation by §2.3.2. The emitted `source` is `carried_forward` when a High Command summary bound at least one theatre this turn, else `fallback_synthesized`. Keep the rule that a power not at war always holds. In §2.2.5 replace the sentence that the runner hands each summary to the power's next turn: the runner passes no prior standing orders, so every runner turn is planned from the situation. Invariant: A theatre's posture is re-planned from the situation every turn unless a High Command summary at most 3 rounds old binds it. Refinement after the first batch. In §2.3.2 state: under a bound posture the ground objectives follow that posture. `Offensive` and `Balanced` use capture targets in reach when there are any (3 and 1 respectively) and otherwise the advance rule; `Defensive` and `Hold` use their own rows. |
| REV-002 | 🔴 Blocker | Zoom-Out, Codebase Details, Hostile Critic, Implementation Readiness | **Unmeetable goal**: G-4 requires a ground attack from every power at war for 10 rounds, but the USA's units are across an ocean and the AI carries nothing by sea. | Limit the ground-attack clause to powers with a land route to a hostile hex. | ACCEPTED (MODIFIED) | Reword G-4: in each recorded-seed game, every major power that is at war for 10 rounds or more commits at least one production order and one research investment; every major power that has land contact in 10 rounds or more commits at least one ground attack; Poland capitulates by round 26. Define land contact in §1.4: a round in which the power is at war and at least one of its theatres has a hostile hex within the reach of §2.3.2. Add `rounds_with_land_contact: u32` to `PowerActivity` in §2.2.5. Refinement after the first batch. Define reach by land, once, in §1.4 and §2.3.2: a hostile hex is in reach of a theatre when a land route of at most 8 hexes (tuning) leads to it from one of the theatre's ground units, over land the power may enter and hostile land. Land contact in §1.4 and `PowerTurnReport.land_contact` use this reach. Capture targets are chosen only among hostile hexes in reach. Enemy strength for the ratio still counts spotted hostile ground units within 8 hexes by distance. Invariant: A hostile hex across water is never in reach. |
| REV-003 | 🔴 Blocker | Codebase Details | **Unimplementable rule**: Production rule 3 needs each power's force-class shares at scenario start, which no planner input can read. | Use named tuning shares, or add the starting shares to `PlannerInput` and say who fills them. | ACCEPTED (MODIFIED) | Rewrite production rule 3 of §2.3.1 so it needs only the view: each new item is of the force class (ground, air, naval) that is furthest below fixed target shares of the power's current forces, counted as ground units, air wings and ships the power owns in the view. The target shares are tuning values: ground 60%, air 20%, naval 20%. A class is skipped when the power has no type of that class it can pay for, or no supplied port (naval) or airfield (air) of its own. Refinement after the first batch. In production rule 3 of §2.3.1: the power's current forces per class include the items already in its production queue. Second refinement. In production rule 3 of §2.3.1: items proposed earlier in the same plan count as queued when the next item's class is chosen. |
| REV-004 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Hostile Critic, Implementation Readiness | **Priority contract**: Theatre `priority` has no assignment rule, upper bound or tie order, while the TypeScript consumer accepts only 1 to 5 and most powers have more than five theatres. | Bound `priority` to 1..=5 with ties allowed, state the ranking rule and break ties by command-node order. | ACCEPTED | Define `priority` as an integer from 1 to 5, ties allowed, in §2.2 and §2.4: 1 for the main-effort theatre; 2 for other theatres with a hostile hex in reach; 3 for theatres that advance with no hostile hex in reach; 4 for theatres of a power at war that hold; 5 for every theatre of a power not at war. Theatres are executed by priority, then by command-node identifier. A bound High Command priority outside 1 to 5 makes that entry unusable (see REV-011). Invariant: Theatre priority is an integer from 1 to 5. |
| REV-005 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Hostile Critic | **Missing output**: `plan_theater` needs `national_focus`, but `StrategicTurnPlan` never returns it, so an outside caller cannot supply it. | Return `national_focus` as a typed field and say how a caller holding only standing orders rebuilds it. | ACCEPTED | Resolve together with REV-006. Split the strategic planner's output in §2.2: `plan_strategic_turn(input) -> StrategicTurnPlan` returns only `candidates`. A new function `plan_theater_directives(input: &PlannerInput) -> Result<TheaterDirectivePlan, StandardAiError>` returns `theater_directives`, `national_focus: Option<HexCoord>` and `standing_orders`. `plan_theater` keeps its `national_focus` parameter and the design says its source is `TheaterDirectivePlan.national_focus`. A caller that holds no focus passes `None`; air and naval theatres then support the nearest capture target of their own power that the view shows. Add `plan_theater_directives` to §4.1 and to the diagram. |
| REV-006 | 🟡 Major | Comprehension, Hostile Critic | **Turn sequence**: The design does not fix when directives, focus and summary are computed, and computing them before candidates apply leaves them describing peace after a decision declares war. | Add a numbered `play_power_turn` sequence that derives them after strategic actions are committed. | ACCEPTED | Add a numbered sequence to §2.2.4 for `play_power_turn`: (1) check the options and that the game has no victor, before any engine change; (2) from `TurnStart`, enter the strategic stage; (3) call `plan_strategic_turn` on the current view (the Stage 2 validation view while in the strategic stage) and validate and apply its candidates in order; (4) leave the strategic stage if it is open; (5) call `plan_theater_directives` on the view as it now stands, so that directives, focus and summary reflect a war or an alignment that a decision has just brought; (6) plan and execute each theatre in priority order; (7) return the report. Keep the entry-stage table only for what differs per stage. Invariant: Theatre directives, national focus and the standing-order summary are derived after the strategic candidates are applied. |
| REV-007 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details, Implementation Readiness | **Second game loop**: The 3-round hash must match on `wasm32`, but `run_match` is native only, so that check needs a copy of the loop that can drift. | Compile `run_match` on all targets and gate only `run_batch`, its threads and the tool. | ACCEPTED | Make `run_match` available on every target. Only `run_batch`, its threads and the tool are native only. Update §1.1, §2.1, §2.2.5, §2.2.7 and INV-9 to say so, and say that the 3-round hash on `wasm32` is produced by `run_match` with `round_limit` 3. Invariant: The game loop exists once and runs on native targets and on wasm32. |
| REV-008 | 🟡 Major | Zoom-Out, Hostile Critic | **Stalled advances**: The executor skips waypoints on friendly ground and guides only 16 hexes, so units can stop for good at coasts or neutral borders. | Have the theatre planner compute the land route and issue one nearby intermediate objective each turn. | ACCEPTED (MODIFIED) | Rewrite the last row of the theatre table in §2.3.2: the theatre planner itself finds a land route from the theatre's units to the nearest hostile hex with victory points, over land the power may enter, and each turn gives the free units one intermediate objective on that route no further than 12 hexes (tuning) from them, of an objective kind that the executor moves toward on friendly ground. With no land route, every unit holds. Add to §4.3.1 that a test covers a target more than 16 hexes away around a concave coast. Refinement after the first batch. In the advance row of §2.3.2: the intermediate objective is set per unit as the point of the route at most 12 hexes (tuning) ahead of that unit; units with the same point share one objective. Second refinement. In the advance row of §2.3.2: the land route is traced from each free unit to the shared target hex, and that unit's intermediate objective is the point of its own route at most 12 hexes (tuning) ahead of it. A unit with no land route to the target holds. |
| REV-009 | 🟡 Major | Codebase Details | **No backing data**: Unit types carry no unlock date or age, so "the newest unlocked unit type" cannot be computed. | Choose by a computable rule, such as the costliest affordable type with ties by `UnitTypeId`. | ACCEPTED | In production rule 3 replace 'the newest unlocked unit type of that class that the power can pay for' with: the costliest unit type of that class whose requirements the view shows as met (technology tier, manpower, materials), ties by unit-type identifier. |
| REV-010 | 🟡 Major | Codebase Details | **Missions never start**: The executor rejects escort and raid missions for a task force away from the route, and the design has no approach step. | Move a distant task force toward the route first and assign the mission once it is in range. | ACCEPTED | Add an approach step to the sea rules of §2.3.2: a task force that is not in or next to a sea zone of its route is ordered to move toward the nearest sea zone of the route, and gets the convoy mission in the first turn in which it is in range. A task force assembled this turn gets its first order next turn. |
| REV-011 | 🟡 Major | Boundary, Hostile Critic | **Optional hint blocks the fallback**: A prior summary over a cap is refused outright, so valid model-written orders can make the fallback turn fail. | Treat an unusable summary or entry as absent and read only theatre, posture and bounded priority from it. | ACCEPTED | A prior summary is a hint and never an error. In §2.4 state that the planner reads only `major_power_id`, `turn`, `source` and, per entry, `theater_command_id`, `posture_guidance` and `priority`; it ignores the texts. A summary for another power is treated as absent. An entry that names no theatre of the power, or has a priority outside 1 to 5, is ignored; entries beyond the first 32 are ignored. Remove the error code `InvalidStandingOrders` from §2.5. Invariant: No content of a prior standing-order summary can make an AI turn fail. |
| REV-012 | 🟡 Major | Boundary, Comprehension | **Cap overflow**: Per-field limits allow far more than the 16,384-byte total, `fallback_reason` is uncapped and no truncation rule exists. | Define a deterministic truncation order and cap `fallback_reason`. | ACCEPTED | In §2.4 set caps that add up: `national_intent` at most 1,024 bytes; `fallback_reason` at most 256 bytes; `objectives_summary` at most 256 bytes; `constraints` always empty in this release; at most 32 entries. State the truncation rule: a text is cut at a character boundary to its cap; an `objectives_summary` that cannot name all targets names the highest-scored ones and ends with the count of the rest. With these caps the serialized summary stays under 16,384 bytes. |
| REV-013 | 🟡 Major | Hostile Critic | **Turn left stuck**: An error after the strategic stage is entered can leave the engine where `end_turn` is refused, with no recovery stated. | Check all options before the first engine change and leave the stage on every live-session error, or document recovery. | ACCEPTED | Add to §2.2.4 and §2.5: all option checks happen before the first engine change. When an error arises while the strategic stage is open and the session is not poisoned, the turn player leaves the strategic stage before it returns the error, so that the caller can still call `end_turn`. `StandardAiError` gains `stage_on_return: Option<TurnExecutionStage>` (absent for planner errors). A poisoned session cannot be recovered; the error says so. Add to §4.3.1 that fault-injection tests end with a successful `end_turn`. Invariant: After a non-fatal error of the turn player the engine accepts `end_turn`. |
| REV-014 | 🟡 Major | Boundary | **Unbacked fog guarantee**: `SimulationEngine` still exposes enemy views and the full-state hash, so a signature check cannot show the turn player reads only its own side. | List the trait methods the turn player may call and verify with a wrapper engine and a canary test. | ACCEPTED (MODIFIED) | In INV-4 list the `SimulationEngine` methods the turn player and the runner's loop may call to decide: `static_scenario`, `role_topology`, `turn`, `active_power`, `active_side_id`, `stage`, `victor`, `active_fow_view`, `stage2_validation_view`, `begin_stage2`, `finish_stage2`, `validate_action`, `apply_action`. They never call `fow_view` for a named side, `theater_fow_slice`, `render_slice`, the observer methods, `turn_event_log` or `combat_reports`, and never decide on `state_hash`. The runner reads `state_hash` and the public diplomacy of the active view only to fill its summary. State in §4.3.1 two tests: a wrapper engine that fails on a forbidden call (the executor's own `state_hash` call is allowed), and a canary in which two games that differ only in enemy units no unit of the side can see give equal plans and summaries. |
| REV-015 | 🟡 Major | Codebase Details, Comprehension | **Cannot compile**: The blanket `serde` rule covers types that hold data with no serialized form, in crates INV-10 forbids changing. | Exempt `PlannerInput` and `MatchJob`, and skip `steps_applied`. | ACCEPTED | Narrow the serde sentence of §2.2: the data types a caller receives or stores derive serialization (`StrategicTurnPlan`, `TheaterDirectivePlan`, `TheaterDirective`, `StandingOrderSummary`, `PowerTurnReport`, `TurnOptions`, `MatchOptions`, `MatchSummary` and its parts, `StandardAiErrorCode`). `PlannerInput`, `MatchJob` and `StandardAiError` do not. Keep the sentence that `steps` fields are left out when serialized. |
| REV-016 | 🟡 Major | Comprehension, Codebase Details | **Contradiction**: §2.2 says every public function returns `Result`, but `run_match` returns a bare `MatchSummary`. | Name `run_match` as the exception that reports failure in its outcome. | ACCEPTED | In §2.2 name `run_match` as the exception: it always returns a `MatchSummary` and reports a failure in `outcome`. |
| REV-017 | 🟡 Major | Comprehension | **Operator output**: The default text format does not say what a game line, failure or replay mismatch tells the operator, or how `--rounds` appears. | List the facts each line must carry and show one example. | ACCEPTED | In §2.2.6 state what a `text` line carries: scenario identifier, seed, outcome (the winning side, or `failed` with the error code, its message and, when known, the round and power), final round, both victory-point totals, the final state hash and, with `--verify-replay`, `replay ok` or `replay MISMATCH`. The closing line counts games, victories per side and failures. Round digests are printed as indented lines under their game. Give one example line in prose form, for instance: `europe_atlantic seed 1939: allies win in round 150, VP 640 to 410, hash 3f9a..., replay ok`. |
| REV-018 | 🟡 Major | Implementation Readiness | **Verification gap**: No listed test command enables feature `cli`, so the tool is never tested while verification passes. | Add a `cargo test -p standard_ai --features cli` command. | ACCEPTED | Add `cargo test -p standard_ai --features cli --no-fail-fast` to §4.3.1 and say it covers the tool. |
| REV-019 | 🟡 Major | Implementation Readiness | **Unmeasured goal**: G-7 sets per-turn time limits, but no output, command or deliverable measures them. | Add a timing probe outside the deterministic summaries, with native and `wasm32` commands. | ACCEPTED (MODIFIED) | Add a flag `--timings` to §2.2.6: the tool then prints to standard error, per game, the median and worst wall time of an AI power turn and the game's total wall time. Timings never enter a `MatchSummary`, which stays deterministic. In §4.3.3 say the native figures of G-7 come from `--timings` and the `wasm32` figure from a scratch Node program that is not added to the repository. Invariant: Wall-clock time never enters a match summary. Refinement after the first batch. In §2.2.5 add a native-only function `run_batch_timed(jobs, options, worker_count) -> Result<Vec<TimedMatch>, StandardAiError>`, where `TimedMatch` holds `summary: MatchSummary` and `timings: MatchTimings { power_turn_median_micros: u64, power_turn_worst_micros: u64, total_micros: u64 }`. `run_batch` returns the same summaries without timings. `MatchTimings` is not deterministic, is never part of a `MatchSummary` and is what `--timings` prints. Add it to the serde list only as a type that is not serialized into summaries. INV-1 keeps its rule: the clock is read only to fill `MatchTimings`, never to decide. Adjust INV-9 if needed: the clock is read on native targets only. |
| REV-020 | 🟡 Major | Hostile Critic | **Unproven budget**: The main turn cost sits in upstream code this cut may not change, and no response to missing G-7 is stated. | Measure an action-and-projection budget early and say what happens on a miss. | ACCEPTED (MODIFIED) | Add under the goals table in §1.3: the build measures G-7 early, on the largest power at war, before the heuristics are tuned. If a figure is missed, the build raises a design amendment that either caps the actions of a power turn by a fixed number or revises the goal. The crate never cuts a turn short by the clock. Invariant: An AI turn is never shortened by elapsed time. |
| REV-021 | 🟡 Major | Zoom-Out | **Advisory on pin (unverified)**: The workspace `serde_json` pin the tool would use is reported as affected by a December 2026 advisory. | Confirm at the primary source and, if it holds, record the version bump for the integration branch. | REJECTED | Rejected for this design. The finding is unverified, concerns a feature the workspace does not enable, and a version bump of a workspace pin is outside this cut (INV-10). It is already recorded for the integration branch in the hand-off notes of `europe_atlantic_scenario`. |
| REV-022 | 🟢 Nit | Comprehension, Boundary, Conciseness | **ARCHITECTURAL_DIVERGENCE**: The brief lists factory builds for this cut, but no rule builds a military factory and §3.3 does not defer it. | Add a §3.3 row with a reason, or add the rule. | ACCEPTED | Add a row to §3.3: building new military factories (`BuildMilitaryFactory`) is deferred because conversion of civilian factories covers wartime industry in this release; revisit when games show powers with idle raw materials. |
| REV-023 | 🟢 Nit | Comprehension | **No owning theatre**: Sea and garrison duties are worded per power or hex while planning runs per theatre, so two theatres could take one duty. | State which theatre owns each convoy route and victory hex. | ACCEPTED | State in §2.3.2: the garrison of a victory hex belongs to the theatre whose unit stands on it, or else whose unit is nearest; the escort or raid duty of a convoy route belongs to the theatre with ships whose ships are nearest to the route. Ties go to the lower command-node identifier. Report-only note: the convoy-duty owner is now as REV-025 states (the theatre of the task force that gets the duty, or of the port ships assembled for it). The garrison part of this resolution is unchanged. No design edit. |
| REV-024 | 🟢 Nit | Comprehension | **Ambiguous ratio**: "Own strength" names no set of units, and a ratio of exactly 1.5 matches two postures. | Name the units counted and make the bands half-open. | ACCEPTED | In §2.3.2 define own strength as that of the theatre's ground units within the reach, and enemy strength as that of spotted hostile ground units within the reach. Make the bands half-open: at least 1.5 is Offensive; at least 0.8 and below 1.5 is Balanced; below 0.8 is Defensive. With a hostile hex in reach and no spotted enemy, the posture is Offensive. |
| REV-025 | 🟢 Nit | Comprehension | **Undefined term**: "Within reach" is not defined for hostile convoy routes. | Define reach for a route. | ACCEPTED (MODIFIED) | Define it in §2.3.2: a hostile route is in reach when one of its sea zones has a hex within 24 hexes (tuning) of a port where the power holds ships. Refinement after the first batch. In the sea rules of §2.3.2: reach of a hostile route is measured from a port where the power holds ships or from the position of one of its task forces. A task force that holds a duty for a route keeps it while the route stays active and hostile (for a raid) or active and the power's own (for an escort). Second refinement. Replace the 'keeps its duty' wording in the sea rules of §2.3.2 with a rule that needs no memory: every turn, each route duty (escort of an active route the power sends or receives; raid of an active hostile route in reach) is given to the power's task force at sea that is nearest to the route and has no duty yet this turn, ties by task-force identifier. When no task force of the power is at sea within 24 hexes (tuning) of the route, one is assembled at the nearest port that holds suitable ships. The duty belongs to the theatre that commands that task force or those port ships. The approach step stays: a task force not yet in or next to a sea zone of its route moves toward it and gets the mission once in range. Third refinement (answer to the secondary decision: option 1). In the sea rules of §2.3.2: each duty goes to the power's nearest free task force at sea at any distance; a task force is assembled, at the nearest port that holds suitable ships, only when the power has no free task force at sea. Remove the 24-hex condition from the assembly clause (the 24-hex reach of hostile routes stays). Keep: routes are taken in identifier order; the approach step; a task force assembled this turn gets its first order next turn. |
| REV-026 | 🟢 Nit | Comprehension, Hostile Critic | **Seed list edges**: Duplicate seeds, descending ranges and huge ranges have no stated result. | Cap the job count before expanding ranges and exit 2 naming the bad entry. | ACCEPTED | In §2.2.6 state: a seed list may name at most 4,096 games, counted before any range is expanded; a duplicate seed, a range whose end is below its start, or a list over the limit gives exit code 2 with a message that names the entry. |
| REV-027 | 🟢 Nit | Comprehension | **Failure record**: `Failed` requires a turn and power that some failures lack, and a failed game's counters are undefined. | Make those fields optional or define their values. | ACCEPTED | In §2.2.5 make `turn` and `major_power_id` of `MatchOutcome::Failed` optional, and state that the counters of a failed game hold what was counted up to the failure. |
| REV-028 | 🟢 Nit | Hostile Critic | **Starved rules**: A long production queue could fill the 64-candidate cap and silently drop research and later rules. | Give production its own sub-cap and report what was cut. | ACCEPTED | In §2.3.1 give each rule its own share of the 64 candidates: decisions first and uncapped within the total; upkeep at most 16; production at most 24; research 1; industry 1; refit at most 4. State that a rule's candidates beyond its share are not proposed. |
| REV-029 | 🟢 Nit | Comprehension | **Unspecified field**: Nothing says what goes into `constraints`. | State its content, or that it is empty. | ACCEPTED | Covered by REV-012: `constraints` is always empty in this release. State it in §2.4. |
| REV-030 | 🟢 Nit | Implementation Readiness | **Unpinned stop state**: `round_limit` does not say whether the hash is taken before or after the last round's `end_turn`. | Define the stopping state. | ACCEPTED | In §2.2.5 define it: with `round_limit` N the game stops at the start of the first power turn of round N + 1, after the last `end_turn` of round N; the hash and victory points are read there. |
| REV-031 | 🟢 Nit | Zoom-Out | **No time budget**: The mandatory full-game test command could take more than 80 minutes per pass. | Reuse one batch pass across goals and state a total budget. | ACCEPTED | In §4.3.1 state that the release test plays the eight recorded-seed games once, as one batch with replay verification, and that all full-game goals are checked on that one result; seed 1939 is played a second time for the repeat-run check. The command has a budget of 30 minutes on the build machine; over budget is handled like a G-7 miss. |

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
| REV-032 | 🟡 Major | Zoom-Out, Comprehension, Boundary, Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Dependency list**: §2.7 omits `serde_json` and the workspace crates, and the harness's `wasm32` dev-dependencies are not listed. | List dependencies with their target and feature gating. | [DEFERRED_TO_IMPLEMENTATION] | The build lists the crate's dependencies with their target and feature gating in `Cargo.toml`. |
| REV-033 | 🟢 Nit | Comprehension | **[DEFERRED_TO_IMPLEMENTATION] Harness function**: The new harness function has no name or signature. | Name it during the build. | [DEFERRED_TO_IMPLEMENTATION] | The build names the harness function. |
| REV-034 | 🟢 Nit | Boundary | **[DEFERRED_TO_IMPLEMENTATION] Pack loader**: The design does not say the tool loads packs through the validating loader. | Use the `scenario_schema` loader. | [DEFERRED_TO_IMPLEMENTATION] | The build loads packs through the validating `scenario_schema` loader. |
| REV-035 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Source of `scenario_id`**: Pack metadata has no such field. | Read `StaticScenario::meta().scenario_id`. | [DEFERRED_TO_IMPLEMENTATION] | The build reads the identifier from `StaticScenario::meta()`. |
| REV-036 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Coverage signal**: The raw-material coverage field is unnamed and reads 0 before the first economy pass. | Use `last_ic_headroom_bps` and decide the starting case. | [DEFERRED_TO_IMPLEMENTATION] | The build uses `last_ic_headroom_bps` and treats the first round as short coverage. |
| REV-037 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Hash update rule**: The `recorded.rs` module doc would wrongly say the new hash changes only with the pack. | Give the AI-game hash its own update rule. | [DEFERRED_TO_IMPLEMENTATION] | The build documents in `recorded.rs` that the AI-game hash also changes with the AI. |
| REV-038 | 🟢 Nit | Hostile Critic | **[DEFERRED_TO_IMPLEMENTATION] Silent batch**: Nothing is printed until every game finishes, so an interrupted batch loses all results. | Optionally report each finished game on standard error. | [DEFERRED_TO_IMPLEMENTATION] | The build may report each finished game on standard error. |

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
| REV-039 | 🟢 Nit | Zoom-Out | **Reopens CINV-1 / RSK-122**: Asks to drop the planner's random stream, which the brief requires as an isolated stream. | No change, since INV-3 already cites RSK-122. | REJECTED | Rejected: the architecture brief requires the isolated AI stream (CINV-1), and INV-3 follows it. |

#### REV-039: Request to drop the AI random stream

* **Scope**: INV-3, §2.2.1 `match_seed`, §2.3.2 main-effort tie.
* **What's Wrong**: The reviewer notes that only one tie-break draws from the stream. The stream and its key are a settled data boundary of this cut in the brief.
* **How to Fix**: Nothing to change.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-040 | 🟢 Nit | Comprehension | **Tie-break wording**: "Fixed order first, then a random draw" reads as if no tie could remain to draw. | Say that a rule naming a draw uses it instead of the fixed order. | ACCEPTED | In §2.3 say: ties are broken by a fixed order (identifier, then hex); a rule that names an AI random draw uses the draw in place of the fixed order. |
| REV-041 | 🟢 Nit | Comprehension | **CLI spellings**: `--rounds` reads like a count, and `1939..1946` is inclusive unlike Rust's `..`. | Consider clearer spellings, or keep "inclusive" in the help text. | ACCEPTED (MODIFIED) | Rename `--rounds` to `--round-digests`. Keep `a..b` and keep the word 'inclusive' in its description. |
| REV-042 | 🟢 Nit | Comprehension | **Tag source**: `CINV` and `RSK` tags are used without naming the document that defines them. | Add the brief to §1.4. | ACCEPTED (MODIFIED) | Add to §1.4 that `CINV-` invariants and `RSK-` decisions are defined in `docs/openspec/architecture_brief.md`. Small addition while this finding's section is open: add the root `Cargo.toml` member lines and `Cargo.lock` to the list in §3.1, so the INV-10 check of §4.3.1 matches what the cut changes. |
| REV-043 | 🟢 Nit | Implementation Readiness | **Tier mismatch**: INV-9 says "compile and run" but its tier is only `linter`. | Set `unit` and `linter`. | ACCEPTED (MODIFIED) | Set the tier of INV-9 in §4.2 to `unit, linter`. Correction after the first batch: the structure check allows exactly one tier in the `Primary Verification Tier` column of §4.2. Set INV-9 to `unit` there (its `wasm32` test is the primary check); the `wasm32` build command stays in §4.3.1. |
| REV-044 | 🟢 Nit | Conciseness | **Redundant column**: The policy column in §4.2 is fully determined by the tier column. | Shorten only if the structure check allows it. | REJECTED | Rejected: the structure check of the design expects both columns. |
| REV-045 | 🟢 Nit | Conciseness | **Restated rules**: Several goals, INV-5 and §2.8 repeat other invariants and rules. | Replace repeats with ID references and keep all IDs. | ACCEPTED (MODIFIED) | Where INV-5 and §2.8 only repeat §2.2.4, shorten them to a reference. Keep every identifier and every goal row. |
| REV-046 | 🟢 Nit | Conciseness | **Repeated narrative**: The paragraph under the diagram, the stage table rows and one §3 note repeat themselves. | State each once. | ACCEPTED | State each of the repeated sentences once (the paragraph under the diagram, the entry-stage table, the §3 note). |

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

## Iteration 2 Review Findings

**Verdict: PASSED.** 54 new findings: 0 Blockers, 14 Majors, 40 Nits. PASSED means only that no Blocker was raised. The Majors are not resolved, and every new row awaits a disposition.

The Majors fall into three groups:

1. **Behaviour that stalls or undoes itself:** REV-051, REV-052, REV-056, REV-057, REV-058.
2. **Contracts with callers:** REV-047, REV-048, REV-049, REV-050.
3. **Rules and output that can be read two ways or cannot be checked:** REV-053, REV-054, REV-055, REV-059, REV-060.

Choices for the author, where there is more than one reasonable fix: REV-047, REV-049, REV-056, REV-060, REV-062 (one option changes REV-005) and REV-068.

No finding asks to reverse a logged decision, so Table 3 is empty. Four Majors show a condition of an accepted decision that the design cannot meet as written: REV-047 (REV-006), REV-048 (REV-001), REV-049 (REV-013) and REV-051 (REV-010).

* `🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)`
* **ReviewDispatch:** `batch; peak 4/4; eligible 7; delivery`. The four heavy reviewers were requested on `opus` at `medium` effort; no substitution was reported.
* **Context read by the synthesizer:** the design, the whole `architecture_brief.md`, `review_triage_log.md` and this report. `architecture_triage_log.md` does not exist.
* **Evidence limits:** claims about source code and pack data are as the reviewers reported them; the synthesizer did not re-check them. Nothing was built or run. Some reviewers read only parts of the brief.

### Table 1: Macro Architecture Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-047 | 🟡 Major | Zoom-Out, Boundary | **No fallback route (ARCHITECTURAL_DIVERGENCE)**: The orchestrator's `FallbackPolicy` seam asks for pieces of a turn, some before any action is applied, and the design never says which functions serve it. | Add a short contract in §2.2 that maps each seam call to the planner functions and says where the stored summary can lag, and correct §1.1 to match. | ACCEPTED (MODIFIED) | Add a short subsection to §2.2, 'Use through the orchestrator's fallback seam', addressed to `wasm_bridge`, which does the wiring. `play_power_turn` is for callers that own the whole turn (the match runner, computer opponents in the browser). The orchestrator owns stage entry, the action log, theatre execution and `end_turn`, so its seam uses the planners: for the strategic call, `plan_strategic_turn` and then `plan_theater_directives` on the view the seam passes, with the match seed supplied by the bridge, which holds the match; the summary returned there is provisional and may lag a war that a decision starts in the same turn. For each theatre call, `plan_theater_directives` on the current view and then `plan_theater` for that theatre. The guarantee that directives are derived after the candidates are applied holds for `play_power_turn` only. Correct §1.1 to match. Refinement: add two sentences to the seam subsection (§2.2.8). First, the present seam returns only a plan bundle for a theatre, so `garrison_actions` reach the engine only if the bridge applies them; until `wasm_bridge` does, garrisons under the seam are left out of objectives but are not entrenched. Second, the one-owner-per-duty rule of §2.3.2 is guaranteed within one `plan_theater_directives` result; the bridge should derive all theatre calls of a turn from one such result. Both are recorded for `wasm_bridge` in the hand-off notes. Applied with two precisions: garrisons stay unentrenched only under an `Offensive` or `Balanced` ground plan, since the executor's hold handling entrenches them otherwise; and one owner per duty also needs the theatre plans to read the view that result read. The per-call derivation above gives way to one derivation at the first theatre call of a turn. |
| REV-048 | 🟡 Major | Boundary | **One-turn binding**: Through the fallback seam the returned summary replaces the High Command summary, so a second fallback turn has no High Command orders to bind. | State that limit, or name the cut that keeps the High Command summary. | ACCEPTED | State the limit in §2.4: the 3-round window needs the caller to pass the High Command summary again each turn. A caller that stores only the latest summary gets one bound turn. Keeping High Command orders for the window is left to `llm_orchestrator` and `wasm_bridge`; this cut changes nothing under `packages/`. |
| REV-049 | 🟡 Major | Boundary, Zoom-Out | **Poison not detectable**: The turn player must act differently on a poisoned session, but the engine trait gives it no way to tell, and `stage_on_return` reads a getter that must not be called then. | Define the rule with trait methods only, by trying `finish_stage2` and treating a failure as a session that may be unusable. | ACCEPTED (MODIFIED) | Rewrite the error rule of §2.2.4 and §2.5: after an engine error while the strategic stage is open, the turn player tries `finish_stage2` once and makes no other engine call. `stage_on_return` is `LiveExecution` when that attempt succeeded and absent when it failed or was not made; in the absent case the message says the session may be unusable. The turn player treats every engine error other than a validation refusal as final for the call. Only the runner, which holds a `TurnEngine`, confirms poisoning with `is_poisoned`. Adjust INV-5 to match. |
| REV-050 | 🟡 Major | Boundary, Codebase Details, Implementation Readiness | **Failed-game values**: `MatchSummary` requires a final round, hash and victory points that do not exist when no engine was built or the session is poisoned. | Make those fields optional, absent in these cases, and say what the `text` line prints instead. | ACCEPTED | In §2.2.5 make `final_turn`, `final_state_hash`, `allied_victory_points` and `axis_victory_points` optional; they are absent when no engine exists or the session is unusable. In §2.2.6 the `text` line prints `no result` in their place. |
| REV-051 | 🟡 Major | Zoom-Out, Codebase Details, Hostile Critic | **Stalled fleets**: A task force whose sea route first leads away from its goal can stop for good and keep the convoy duty, so no escort or raid starts. | Have the planner trace the sea route, order a nearby point on it, measure "nearest" along it and test a route behind a landmass. | ACCEPTED | In the sea rules of §2.3.2: the planner traces the sea route to the nearest sea zone of the route itself and each turn orders the task force to a sea hex on that route within the executor's guidance distance. A task force with no sea route to the convoy route is not free for that duty. |
| REV-052 | 🟡 Major | Codebase Details, Hostile Critic | **Stranded wings**: The chosen rebase airfield can be beyond ferry range, so the engine refuses it every turn and the wing never moves. | Choose only airfields within ferry range and closer to the focus than the current base, so that wings move in hops. | ACCEPTED | In the air rules of §2.3.2: a wing rebases in hops. It chooses among own supplied airfields within its ferry range that are strictly closer to the target than its base, the closest to the target first; with none, it stays. |
| REV-053 | 🟡 Major | Comprehension, Codebase Details, Conciseness | **Two air rules**: A fighter with no target is told both to patrol its own base and to rebase, and no directive is named for a rebasing or staying wing. | State the directive and rebase for each wing class when the target is in range, out of range or missing. | ACCEPTED | Replace the air prose of §2.3.2 with a small table, one row per class, with three columns: directive with a target in range; order with no target in range and a hop available; order with neither. Fighter: air superiority over the target; rebase one hop; air superiority over its own base. Tactical bomber: close air support at the target; rebase one hop; stand down. Strategic bomber: strategic bombing of the nearest hostile hex with factories in range, else interdiction around the target in range; rebase one hop; stand down. Naval patrol: reconnaissance patrol around its own base in every case, no rebase. State that a wing that rebases gets no other order that turn, and that a power not at war stands every wing down. The target is the nearest capture target of the wing's own power, or the `national_focus` for a theatre with no ground units. |
| REV-054 | 🟡 Major | Comprehension | **Missing source value**: The §2.4 table allows `source` only two values, yet orders bind only when it is `high_command`. | Type `source` with all three values and keep the note that the Standard AI emits only two. | ACCEPTED | In §2.4 type `source` with all three values (`high_command`, `carried_forward`, `fallback_synthesized`) and say the Standard AI reads all three and emits only the last two. |
| REV-055 | 🟡 Major | Comprehension | **Garrison movement**: The design does not say whether the chosen garrison unit marches to an empty victory hex or holds where it stands. | State the movement, the distance measure, the land-route need and the one-hex-per-unit rule. | ACCEPTED (MODIFIED) | Decide together with REV-056. In §2.3.2: a garrison is the unit that already stands on an own victory hex within 4 hexes (tuning) of a hostile hex or a spotted hostile ground unit. No unit marches to an empty victory hex to garrison it. |
| REV-056 | 🟡 Major | Codebase Details | **Garrisons walk off**: Under `Offensive` or `Balanced` the executor lets a holding unit attack and advance, so a garrison can leave its victory hex. | Entrench garrisons from the turn player before the executor call, or say that garrisons may counter-attack and advance. | ACCEPTED (MODIFIED) | Garrisons are kept out of every objective. `plan_theater` returns `TheaterOrders`: `plan: Option<TheaterPlanBundle>` and `garrison_actions: Vec<TurnAction>` (one `EntrenchUnit` per garrison). The turn player validates and applies the garrison actions before the theatre's executor call; an outside caller does the same. Update §2.2.3, the sequence of §2.2.4, the seam subsection and §4.1 wording where they name the return type. |
| REV-057 | 🟡 Major | Hostile Critic | **Starved production**: Upkeep, research and a factory conversion each turn spend capacity before the queue is funded, which can leave little for building units. | Reserve a share of capacity for the queue, and convert or develop only from what is left. | ACCEPTED (MODIFIED) | Add a capacity rule at the top of §2.3.1: at war, upkeep, research, industry and refit together may spend at most 40% (tuning) of the power's available industrial capacity; a conversion or a mine is proposed only when its cost fits in that share; the production queue is sized from the capacity that is left. Add to §4.3.1 that a test with a small wartime economy shows units still being completed. |
| REV-058 | 🟡 Major | Hostile Critic | **Plan caps overflow**: Forces can grow past the executor's 128-objective cap, and the design does not say which units or wings are left out. | State a deterministic overflow order and what the rest do, count the omitted ones, and stop producing for a full theatre. | ACCEPTED (MODIFIED) | In §2.2.3 and §2.3.2: a theatre in which every ground unit only holds gets no operational plan objectives of its own; the executor's hold fallback covers it. Otherwise units are given objectives in order of distance to the enemy, nearest first, up to the caps; air wings in identifier order. Units beyond the caps get no order that turn and are counted in a new `PowerTurnReport.units_without_orders: u32`. In production rule 3, an item joins the nearest theatre that commands fewer than 128 units of its class; with none, the class is skipped. |
| REV-059 | 🟡 Major | Comprehension | **Coordinates only**: Standing orders read by players and theatre prompts name places only as hex coordinates, so a reader cannot tell which city is the main effort. | Add city and theatre names beside the coordinates and show one example. | ACCEPTED (MODIFIED) | In §2.4: texts name a theatre by its command-node identifier and a target by its coordinates, with the place name added when the scenario's static data has one for the hex. Give one example text in prose, for instance: `Offensive. Capture (152, 37) Warsaw and (149, 40). Hold 2 victory hexes.` |
| REV-060 | 🟡 Major | Comprehension, Implementation Readiness | **Unprovable check**: The §4.3.3 campaign account asks who attacked and what fell, but round digests name no power and `text` output omits capitulations. | Add per-power attacks to `RoundDigest` and say where capitulations print, or narrow the check to what `json` holds. | ACCEPTED (MODIFIED) | In §2.2.5 replace `RoundDigest.ground_attacks` with `allied_ground_attacks` and `axis_ground_attacks`, and add `capitulations: Vec<NationId>` for nations that fell in that round. In §2.2.6 say a `text` digest line shows the round, both scores, both attack counts and the nations that fell. In §4.3.3 say the account is written from the `json` output with round digests. |
| REV-061 | 🟢 Nit | Boundary | **No `fallback_reason` writer**: §2.4 says the orchestrator fills the reason in, but its coordinator only stores what the policy returns. | Say that the bridge, as the policy implementer, writes it. | ACCEPTED | State in §2.4 that the Standard AI always leaves `fallback_reason` empty and the bridge or orchestrator writes it. |
| REV-062 | 🟢 Nit | Conciseness | **Naval focus unused (REV-005)**: §2.2.3 says naval theatres support `national_focus`, but no sea rule uses it. | Add the naval use, or record that naval planning ignores the focus, which changes REV-005. | ACCEPTED | State in §2.2.3 and §2.3.2 that only air theatres use `national_focus`; the sea rules ignore it. |
| REV-063 | 🟢 Nit | Comprehension | **Which posture wins**: `plan_theater` does not say whether it follows the directive's posture or derives its own. | State that it takes the directive's posture and that a power not at war still holds. | ACCEPTED | State in §2.2.3 that `plan_theater` follows the posture of the directive it is given. |
| REV-064 | 🟢 Nit | Comprehension | **Overlapping priorities**: A `Defensive` theatre has a hostile hex in reach and also holds, so it matches priority 2 and priority 4. | Say that the first matching clause applies. | ACCEPTED | State that the priority rules are read in order and the first that matches applies. |
| REV-065 | 🟢 Nit | Comprehension | **Undefined terms**: "Ready" ground units and "suitable ships" are not defined. | Define each in a phrase. | ACCEPTED | Define in §2.3.2: a ready unit has not acted this turn and has movement left; suitable ships for an escort duty are ships of the escort class, and for a raid, submarines or raiders. |
| REV-066 | 🟢 Nit | Hostile Critic | **Own hex**: It is unclear whether a minor's or an ally's hex counts as "own" for garrisons and defence. | Define "own", and say what a unit with no reachable own hex does. | ACCEPTED | Define in §2.3: an own hex is owned by the power or by a minor nation the power controls. A hex of another power of the same side is friendly, not own. |
| REV-067 | 🟢 Nit | Hostile Critic | **Weak power and G-4**: A power outmatched in every contact round stays `Defensive` and may never attack, failing G-4 on correct code. | Keep G-4 and add a narrow counter-attack rule, or name the constant to tune on such a failure. | ACCEPTED (MODIFIED) | No new rule. Name the three posture thresholds and the reach as tuning values in §2.3.2 (they already are) and state in §1.3 under the goals table that G-4 is the check that these values let a power with land contact attack. |
| REV-068 | 🟢 Nit | Zoom-Out | **No return to port**: Damaged task forces keep their duties and spare ones get no order. | Send them to port with `ReturnToPort`, or defer this in §3.3. | ACCEPTED | Add a row to §3.3: returning damaged or idle task forces to port is deferred; ships are repaired when in port (rule 2). Revisit when fleets are seen to waste away at sea. |
| REV-069 | 🟢 Nit | Codebase Details | **Maxed research track**: The lowest-tier rule can pick a track already at its maximum, and research then stops. | Choose only among tracks below their `max_tier`. | ACCEPTED | In research rule 4 exclude tracks at their highest tier; when every track is at its highest tier, no research is proposed. |
| REV-070 | 🟢 Nit | Hostile Critic | **Unbound theatre**: No AI role is defined for a theatre without a commander, and it is disputed whether one can exist. | Confirm that it cannot, or define a non-clashing fallback role and test it. | ACCEPTED (MODIFIED) | State in §2.2.2 and INV-3: a theatre with no bound commander uses a role identifier derived from its command-node identifier, which is not a role of the power. |
| REV-071 | 🟢 Nit | Comprehension | **Untyped summary fields**: §2.4 gives no type for `posture_guidance` or `constraints`. | Type them as `OperationalPosture` and a list of strings. | ACCEPTED | Type every field of the §2.4 tables (`theater_command_id: CommandNodeId`, `posture_guidance: OperationalPosture`, `priority: u8`, `objectives_summary: String`, `constraints: Vec<String>`). |
| REV-072 | 🟢 Nit | Comprehension | **High Command undefined**: The design never says who writes the orders that can bind. | Define High Command in §1.4. | ACCEPTED | Define High Command in §1.4: the staff role that writes a power's standing orders in the orchestrator's strategic stage. |
| REV-073 | 🟢 Nit | Implementation Readiness | **Null reason**: The TypeScript validator refuses an omitted `fallback_reason`, and the design does not say that `None` is written as `null`. | State that the field is always present. | ACCEPTED | State in §2.4 that an empty `fallback_reason` is serialized as `null`, never left out. |
| REV-074 | 🟢 Nit | Implementation Readiness | **Unchecked shape**: No verification compares the summary JSON with its TypeScript consumer. | Pass one serialized summary through the existing validator as a scratch check. | ACCEPTED | Add a row to §4.3.3: one summary emitted by the tool's library is passed through the validator of `packages/agent-prompts-and-memory` in a scratch Node program that is not added to the repository. |
| REV-075 | 🟢 Nit | Boundary | **Inputs unnamed**: §2.8 lists caller tiers but not the untrusted pack path and model-written prior summary. | Name both and say where each is checked. | ACCEPTED | Name them in §2.8: the prior standing-order summary (may be model-written), the tool's arguments and the scenario path. |
| REV-076 | 🟢 Nit | Boundary | **Undecodable summary**: An unknown posture or a negative priority would reject the whole `TurnOptions` before the planner could ignore the entry. | Say that INV-7 covers a well-typed summary and that the bridge passes `None` when one does not decode. | ACCEPTED | Add to the seam subsection: a bridge that cannot decode a prior summary passes none. |
| REV-077 | 🟢 Nit | Boundary | **64-bit seed**: Seeds serialize as plain numbers, which JavaScript rounds above 2^53. | Convert from hex at the bridge, or serialize seeds in the hex form. | ACCEPTED | Add to the seam subsection: the seed crosses the boundary as `MatchSeedHex`; the bridge converts it. |
| REV-078 | 🟢 Nit | Hostile Critic | **Summary lost**: An error during theatre execution discards the standing orders already computed. | Carry the summary on `StandardAiError`, or tell the caller to plan directives again. | REJECTED | Rejected: after an error the caller can call `plan_theater_directives` itself; a second copy on the error type is not needed. |
| REV-079 | 🟢 Nit | Implementation Readiness | **Replay errors**: `replay_verified` and the error code are undefined when replay does not run or returns an error. | Say what each case reports, for example that a replay error counts as `ReplayMismatch`. | ACCEPTED | In §2.2.5: a replay that ends in an error counts as a mismatch: `replay_verified` is false and the outcome is `Failed` with `ReplayMismatch`. |
| REV-080 | 🟢 Nit | Comprehension | **`final_turn` under a limit**: A round-limited game could report round N or round N + 1. | Define which one. | ACCEPTED | Define `final_turn`: the round in which the game ended; under `round_limit` N it is N. |
| REV-081 | 🟢 Nit | Comprehension | **Unlabelled timings**: A timing line is not said to name its game. | Give each timing line the scenario and seed. | ACCEPTED | State that each `--timings` line names the scenario and the seed. |
| REV-082 | 🟢 Nit | Comprehension | **Uncounted stops**: The closing line does not count games stopped at the round limit. | Count them. | ACCEPTED | The closing line also counts games stopped at the round limit. |
| REV-083 | 🟢 Nit | Hostile Critic | **Worker threads**: A very large `--workers` value or a panic in one game can break "never panic". | Cap threads at the job count and report a worker that fails to start or dies. | ACCEPTED (MODIFIED) | In §2.2.5: the number of workers used is the smaller of `worker_count` and the number of jobs. A worker that cannot start or that stops abnormally makes the batch return an error with the new code `WorkerFailed`; add the code to §2.5. Refinement: in the exit-code table of §2.2.6, a batch stopped by `WorkerFailed` gives exit code 1 with the message on standard error and no records. |
| REV-084 | 🟢 Nit | Hostile Critic | **Late-game cost**: The early G-7 measurement uses starting forces and will understate later turns. | Also measure a synthetic late-game force, keeping REV-020 as it is. | REJECTED | Rejected: the `--timings` figures are taken over complete 150-round games, which include the late game. |
| REV-085 | 🟢 Nit | Hostile Critic | **Release test workers**: The 30-minute budget names no worker count, and eight games at the G-7 limit take 80 minutes on one thread. | State the worker count. | ACCEPTED | State in §4.3.1 that the release test uses as many workers as the machine has processor threads. |
| REV-086 | 🟢 Nit | Hostile Critic | **Timing scope**: It is unstated whether `total_micros` includes replay verification. | Say that it does not. | ACCEPTED | State that `total_micros` covers the game and leaves out replay verification. |
| REV-087 | 🟢 Nit | Implementation Readiness | **Hand-off notes**: §4.3.3 sends findings to notes that it does not name. | Name the file, and add it to §3.1 and §4.1 if it is new. | ACCEPTED | Name `docs/openspec/specs/standard_ai/handoff_notes.md` in §3.1 and §4.3.3 and add it to §4.1 with tier `linter`. |
| REV-088 | 🟢 Nit | Implementation Readiness | **Unchecked correction**: No command confirms that the hand-off notes correction was made. | Add one check to §4.3.1. | REJECTED | Rejected: the correction is a §4.1 row and is checked by reading; a test for one sentence of a document is not proportionate. |
| REV-089 | 🟢 Nit | Implementation Readiness | **`xtask` in workspace runs (ARCHITECTURAL_DIVERGENCE, RSK-124)**: §4.3.1 uses plain `--workspace`, which the brief replaces with a form that leaves out `xtask`. | Use `--exclude xtask`, or say that the inclusion is deliberate. | ACCEPTED (MODIFIED) | Keep the workspace commands. Add one sentence to §4.3.1: they follow the repository's existing verification practice, in which `xtask` is part of the workspace and `cargo run -p xtask -- check` is its own gate. |

#### REV-047: The design does not say how it serves the fallback seam

* **Scope**: §1.1, §1.2 item 3, §2.2.2, §2.2.4, §3.2; `types.ts`, `stage2_strategic.ts` and `stage3_operational.ts` in `packages/llm-orchestrator`; the brief's `standard_ai` full-turn `FallbackPolicy` capability; REV-005, REV-006.
* **What's Wrong**: Reviewers report that `resolveStrategicFallback` must return Stage 2 actions and standing directives together, before anything is applied. The directives cannot then be derived after the candidates (REV-006), so a decision that starts a war leaves a stored summary that describes peace. The seam also passes the frozen turn-start view where §2.2.1 requires the Stage 2 validation view, carries no match seed, has no channel for `national_focus`, and runs theatres in `role_id` order instead of priority order. The orchestrator owns stage entry, the action log, theatre execution and `end_turn`, so `play_power_turn` cannot be dropped in without changing `packages/`, which INV-10 rules out.
* **How to Fix**: Add a "Use through `FallbackPolicy`" rule. For the strategic call, the bridge runs `plan_strategic_turn` and then `plan_theater_directives` on the live Stage 2 validation view with the match's seed, and the summary is provisional. For each theatre, it calls `plan_theater_directives` again on the view after Stage 2, then `plan_theater`. Either say that the stored summary may lag a war begun in the same turn, or record a follow-up for `wasm_bridge` or `llm_orchestrator` to refresh it. Limit the "after the candidates" guarantee to `play_power_turn` and correct §1.1.

#### REV-048: High Command orders bind for only one fallback turn through this caller

* **Scope**: §2.4 "Binding orders"; the orchestrator's strategic memory bank; REV-001.
* **What's Wrong**: §2.4 asks the caller to keep the High Command summary and pass it again. The reviewer reports that the bank holds one active summary and each fallback overwrites it with the returned one. A second consecutive fallback turn then has no `high_command` summary, so the 3-round window is out of reach.
* **How to Fix**: State the limit, or name the cut that must keep the High Command summary. The binding rule of REV-001 does not change.

#### REV-049: The turn player cannot tell that a session is poisoned

* **Scope**: §2.2.4 error rules, §2.5, INV-5, §2.8; `turn_engine` design §2.2.2; REV-013.
* **What's Wrong**: `play_power_turn` is generic over `SimulationEngine`, but `is_poisoned` exists only on `TurnEngine`, which §2.8 reserves for the runner. Reviewers report that the fatal signal for a generic caller is the general code `SimCoreError`, which also covers rejections that do not poison, and that infallible getters such as `stage` must not be called on a poisoned engine.
* **How to Fix**: After an engine error while Stage 2 is open, try `finish_stage2` once, which fails closed on a poisoned engine. Name `SimCoreError` and let only the runner confirm poisoning. The reviewers differ on the return value: one sets `stage_on_return` to `None` and never calls `stage()` on an unusable session; the other reports the result of the `finish_stage2` attempt and says in the message that the session may be unrecoverable.

#### REV-050: A failed game cannot fill the summary's required fields

* **Scope**: §2.2.5 `MatchSummary` and `run_match`, §2.2.6 output; REV-027.
* **What's Wrong**: `final_turn`, `final_state_hash` and both victory-point totals are not optional. When `TurnEngine::from_static_scenario` fails there is no engine, and on a poisoned session `victory_points` returns an error and the hash must not be relied on. A placeholder could be read as a real result. REV-027 covers only the turn, power and counters.
* **How to Fix**: Make the four fields optional and absent in these cases, say what `final_turn` holds if it is kept, and say what the `text` line prints.

#### REV-051: A task force can stall behind land and keep its duty

* **Scope**: §2.3.2 **Sea**; `tactical_executor/src/pathfinding/sea.rs`; REV-010, REV-025.
* **What's Wrong**: Reviewers report that the executor's sea guidance covers 16 hexes and 512 nodes around the goal. Beyond that it accepts only moves that reduce straight-line distance, so a coast in the way stops the force. It stays free each turn and gets the same duty again, and no replacement is assembled. The likely case on the real pack is the Soviet task force in the Gulf of Finland and `british_arctic_convoy`; this comes from code and pack data and was not run. No goal or test would detect it.
* **How to Fix**: As for ground advances, have the planner trace the sea route and order a point on it at most 12 hexes *(tuning)* ahead. Measure "nearest" by sea-path length. A force or port with no sea path is not eligible, so the assembly clause can apply. Add a test with a task force behind a peninsula, more than 16 hexes from its route.

#### REV-052: The rebase rule ignores ferry range

* **Scope**: §2.3.2 **Air**; `naval_and_air_ops/src/rules/air.rs`.
* **What's Wrong**: Reviewers report that a rebase beyond three times a wing's range is refused: 24 hexes for the pack's fighters, 42 for tactical bombers, 66 for naval patrol and 72 for strategic bombers. The planner has no memory, so it names the same airfield every turn. Newly built wings can be stranded the same way. The only sign is a growing `degraded_objectives` count.
* **How to Fix**: Choose only among own airfields within ferry range that are strictly closer to the focus than the current base; with none, the wing stays. Test with a focus several ferry ranges away.

#### REV-053: The air rules conflict for a wing with no target

* **Scope**: §2.3.2 **Air**.
* **What's Wrong**: Fighters "fly air superiority over their own base when none is in range", yet "a wing with no target in range rebases". A wing that "stays at its base" has no named directive, although every wing needs one each turn. A reviewer also reports that a non-`StandDown` directive that is out of range from the rebase destination rejects the whole objective, rebase included.
* **How to Fix**: State per wing class the directive and rebase in three cases: target in range, target out of range, no target. Say whether fighters rebase, and send a rebasing wing with `StandDown`.

#### REV-054: The summary type cannot hold a High Command source

* **Scope**: §2.4 table and "Binding orders", §2.2.1 `prior_standing_orders`.
* **What's Wrong**: The same type is output and input. An enum built from the table cannot hold `high_command`, so the binding path cannot work. The reviewer reports that the TypeScript type has all three values.
* **How to Fix**: Type `source` as `high_command`, `carried_forward` or `fallback_synthesized`.

#### REV-055: Garrison movement and choice are undefined

* **Scope**: §2.3.2 free units, "One owner per duty" and the posture table; REV-023.
* **What's Wrong**: An empty victory hex gets a garrison from the theatre whose unit is nearest, but "Garrisons hold and entrench" can mean marching there or freezing in place. The distance measure, the need for a land route and whether one unit can cover two hexes are also unstated.
* **How to Fix**: If the unit should march, say that it is ordered to the hex and entrenches on arrival. Define the distance, require a land route and give each unit at most one hex.

#### REV-056: The executor does not keep a garrison in place under attacking postures

* **Scope**: §2.3.2 theatre table; `tactical_executor/src/executor/ground_phase.rs`, `ground_and_supply/src/executor.rs`.
* **What's Wrong**: Reviewers report that a plan has one posture, and under `Offensive` or `Balanced` every objective may attack, including a hold with entrenchment. A deliberate attack advances and captures, so a garrison that clears an adjacent hex leaves its victory hex and loses entrenchment.
* **How to Fix**: Either keep garrisons out of all objectives and have the turn player apply `GroundAction::EntrenchUnit` before the executor call, recording in §2.2.4 how an outside caller learns which units are garrisons; or reword the rule to allow counter-attack and advance.

#### REV-057: Spending ahead of the queue can starve production

* **Scope**: §2.3.1 rules 2 to 6, G-4.
* **What's Wrong**: The reviewer reports that queuing costs nothing, the queue is funded at `end_turn` from the capacity left, and unused capacity does not carry over. A conversion costs 120 and a military factory yields 12. France, with about 156, would keep about 21 after research and one conversion, before upkeep or refit; an infantry corps costs 60. G-4 counts orders, not deliveries, so this would pass.
* **How to Fix**: Guarantee the queue a share of capacity at war, propose a conversion or mine only when it fits in the rest, size the queue from what is left, and test that a power with France's starting economy still completes units.

#### REV-058: Plans have no rule for more units than the caps allow

* **Scope**: §2.2.3, §2.3.1 rule 3, §2.3.2.
* **What's Wrong**: Production refills the queue for 150 rounds, and the AI does not move units between theatres or by sea, so forces pile up. Each wing and each holding unit needs its own objective. The reviewer reports that a plan over 128 objectives is rejected whole. §2.2.3 says the caps are respected but not what is dropped.
* **How to Fix**: State a deterministic order, for example garrisons and units nearest the enemy first, say what the rest do, count the omitted ones in the report, use the theatre-wide `Hold` posture where every unit only holds, and skip production for a full theatre.

#### REV-059: Standing orders do not name places

* **Scope**: §2.4 `national_intent` and `objectives_summary`.
* **What's Wrong**: The next turn's theatre prompts and players in `web_client` read these texts. A coordinate pair does not say which city is the target, and the pack format has city names.
* **How to Fix**: Name both readers, require the city name beside the coordinate where there is one, use theatre names, and show one example. The byte caps still apply.

#### REV-060: The campaign-account check needs data the outputs lack

* **Scope**: §4.3.3 "The game reads as a war", §2.2.5 `RoundDigest`, §2.2.6 `text` format.
* **What's Wrong**: `RoundDigest.ground_attacks` is one total with no side or power, and `PowerActivity` gives whole-game totals only. The default `text` output lists no capitulations and does not say what a digest line shows.
* **How to Fix**: Either add attacks per power to `RoundDigest` and say what `text` prints, or narrow the check to whole-game attacks, capitulations and score read from `json`. The first changes a public type.

#### REV-061: Nobody writes `fallback_reason` as described

* **Scope**: §2.4 `fallback_reason`.
* **What's Wrong**: The reviewer reports that the reason reaches the policy as `reasonSummary` and the coordinator only scrubs and stores what the policy returns.
* **How to Fix**: Say that the bridge writes it.

#### REV-062: Naval support of the national focus is not defined

* **Scope**: §2.2.3, §2.3.2 **Sea**; REV-005.
* **What's Wrong**: Naval theatres are said to support the focus, but no sea rule uses the focus or any capture target.
* **How to Fix**: Add the naval use, or record that naval planning ignores it. The second changes REV-005 and needs a developer decision.

#### REV-063: `plan_theater` posture source

* **Scope**: §2.2.3.
* **What's Wrong**: The directive carries a posture, and §2.3.2 also derives one from the situation.
* **How to Fix**: The directive wins, and a power not at war still holds.

#### REV-064: Priority clauses overlap

* **Scope**: §2.2.2 `priority`.
* **What's Wrong**: The clauses for 2 and 4 can both match one theatre.
* **How to Fix**: Say that the first match applies, or add "no hostile hex in reach" to the clause for 4.

#### REV-065: Ready units and suitable ships

* **Scope**: §2.3.2.
* **What's Wrong**: An implementer must guess both terms.
* **How to Fix**: Define them.

#### REV-066: "Own hex" for minors and allies

* **Scope**: §2.3.2 garrison rule and `Defensive` row.
* **What's Wrong**: The reviewer reports that the UK commands `polish_front`, whose hexes belong to Poland. If "own" means the power's nation alone, that theatre has no garrisons and nothing to defend.
* **How to Fix**: For example, "owned by the power or a minor it controls"; a `Defensive` unit with no reachable own hex entrenches where it stands.

#### REV-067: A weak power may never attack

* **Scope**: G-4, §2.3.2 `Defensive` row; REV-002.
* **What's Wrong**: The reviewer reports that a `Defensive` unit attacks only an enemy on, or directly blocking, its assigned hex.
* **How to Fix**: Keep G-4. Add a narrow counter-attack rule, or record that such a failure is a tuning signal and name the constant.

#### REV-068: Task forces never return to port

* **Scope**: §2.3.1 rule 2, §2.3.2 **Sea**.
* **What's Wrong**: Repair happens only in port. The pack has six convoy routes, so new ships can pile up unused.
* **How to Fix**: Order damaged or idle forces to the nearest reachable own port, or add a §3.3 row. The production shares stay as settled.

#### REV-069: Research can stop at a maxed track

* **Scope**: §2.3.1 rule 4.
* **What's Wrong**: Investment in a track at `max_tier` is refused. The released pack uses the same maximum for every track and is not affected.
* **How to Fix**: "The lowest unlocked tier among tracks below their `max_tier`".

#### REV-070: Theatre without a commander

* **Scope**: INV-3, §2.2.2 `role_id`.
* **What's Wrong**: The Hostile Critic reports that the executor rejects such a theatre unless it gets an unused role identifier, and that the released pack's theatres are bound. Codebase Details reports that the scenario validator enforces one commander role per theatre, and the brief states a 1:1 binding, which would rule the case out. The brief also says that some minors get a theatre at runtime; no lens checked whether such a theatre has a role.
* **How to Fix**: Confirm the runtime case first. If an unbound theatre can exist, derive a fallback role from the command-node identifier and test it.

#### REV-071: Field types in the summary

* **Scope**: §2.4 table.
* **What's Wrong**: Two fields have content rules but no type.
* **How to Fix**: State the types.

#### REV-072: High Command

* **Scope**: §1.4, §2.4.
* **What's Wrong**: A reader of a cut with no language model cannot tell who writes these orders.
* **How to Fix**: Define it as the `llm_orchestrator` role whose summaries can bind.

#### REV-073: `fallback_reason` must be written as `null`

* **Scope**: §2.4.
* **What's Wrong**: Rust tests would pass whether the field is omitted or `null`, but the consumer accepts only a string or `null`.
* **How to Fix**: State it.

#### REV-074: No compatibility check with the consumer

* **Scope**: §2.4, G-6, §4.3.1.
* **What's Wrong**: "Without conversion" is promised and never tested.
* **How to Fix**: Use `validateStandingDirectivesSnapshotStructure` in a scratch check, so INV-10 still holds.

#### REV-075: Untrusted inputs in §2.8

* **Scope**: §2.8.
* **What's Wrong**: The pack path and the prior summary are not listed as untrusted.
* **How to Fix**: List both with their checks.

#### REV-076: A summary that does not decode

* **Scope**: §2.4, INV-7, `TurnOptions`; REV-011.
* **What's Wrong**: Typed decoding fails before the ignore rule can run. The reviewer reports that the TypeScript side validates both fields today, so the exposure is small.
* **How to Fix**: Bound INV-7 to well-typed input and have the bridge pass `None` otherwise.

#### REV-077: Seeds in JavaScript

* **Scope**: `TurnOptions.match_seed`, `MatchSummary.seed`.
* **What's Wrong**: The reviewer reports that the existing wire contract uses a 16-character hex string. A rounded seed gives different AI draws.
* **How to Fix**: State which side converts.

#### REV-078: Standing orders lost on a late error

* **Scope**: §2.2.4, §2.5, INV-7.
* **What's Wrong**: The summary exists after step 5, but an error in step 6 discards the report, so the next turn's prompts have no orders.
* **How to Fix**: Keep the summary on the error, or state the caller's recovery.

#### REV-079: Replay that does not run or fails

* **Scope**: §2.2.5 `verify_replay`.
* **What's Wrong**: Only equal and unequal hashes are described.
* **How to Fix**: State `replay_verified` and the outcome for a game that fails before replay and for a replay that returns an error.

#### REV-080: Final round of a limited game

* **Scope**: §2.2.5 `round_limit`, `final_turn`.
* **What's Wrong**: The state is read at the start of round N + 1.
* **How to Fix**: Define `final_turn` for this case.

#### REV-081: Timing lines

* **Scope**: §2.2.6 `--timings`.
* **What's Wrong**: "Per game" does not say that the line identifies the game.
* **How to Fix**: Include the scenario and seed.

#### REV-082: Closing line

* **Scope**: §2.2.6 `text` format.
* **What's Wrong**: Victories and failures do not add up to the game count when a limit is used.
* **How to Fix**: Add a count of round-limit stops.

#### REV-083: Batch worker failures

* **Scope**: §2.2.5 `run_batch`, §2.2.6 `--workers`, §2.5.
* **What's Wrong**: Thread creation can fail, and a panic surfaces at join; §2.5 has no code for either.
* **How to Fix**: Start no more threads than jobs, add an error code for a worker that cannot start, and record a dead worker's game as `Failed`.

#### REV-084: G-7 on a late-game force

* **Scope**: G-7, §1.3; split from the finding behind REV-058.
* **What's Wrong**: Turn cost grows with unit numbers.
* **How to Fix**: Add a synthetic late-game measurement.

#### REV-085: Workers in the release test

* **Scope**: §4.3.1 `ai_full_game`; REV-031.
* **What's Wrong**: The budget depends on parallel workers or much faster games.
* **How to Fix**: State the count.

#### REV-086: What `total_micros` covers

* **Scope**: §2.2.5 `MatchTimings`.
* **What's Wrong**: Replay time may or may not be counted against the G-7 game limit.
* **How to Fix**: Exclude it and say so.

#### REV-087: Destination of campaign findings

* **Scope**: §4.3.3, §3.1, §4.1.
* **What's Wrong**: The only hand-off file named belongs to `europe_atlantic_scenario`, and its deliverable covers only one correction.
* **How to Fix**: Name the destination.

#### REV-088: Verifying the notes correction

* **Scope**: §4.1 last row, §4.3.1.
* **What's Wrong**: The `git diff` check shows only that the path may change.
* **How to Fix**: Check that the notes name `web_client` as owner of the mocked staff-cycle run.

#### REV-089: Workspace commands

* **Scope**: §4.3.1; RSK-124.
* **What's Wrong**: Plain `--workspace` includes `xtask`, which can switch on codegen crates in normal builds.
* **How to Fix**: Exclude it, or explain why not.

### Table 2: Implementation Deferrals ([DEFERRED_TO_IMPLEMENTATION])

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-090 | 🟢 Nit | Zoom-Out | **[DEFERRED_TO_IMPLEMENTATION] Route search cost**: A separate route search for each free unit may cost too much against G-7. | Use one backward search from the shared target. | [DEFERRED_TO_IMPLEMENTATION] | The build chooses the search; one backward search from the shared target gives every unit's route. |
| REV-091 | 🟢 Nit | Comprehension | **[DEFERRED_TO_IMPLEMENTATION] Objective kind**: The advance row does not name the `GroundObjective` variant to use. | Choose it during the build. | [DEFERRED_TO_IMPLEMENTATION] | The build chooses the objective kind and proves it with the long-advance test. |
| REV-092 | 🟢 Nit | Codebase Details | **[DEFERRED_TO_IMPLEMENTATION] Active route test**: "Active convoy route" is not defined and the rule crate's own test is private. | Reproduce the rule from the view. | [DEFERRED_TO_IMPLEMENTATION] | The build derives it from the view by the rule the naval crate applies. |

#### REV-090: One search can serve all units

* **Scope**: §2.3.2 advance row, G-7.
* **What's Wrong**: Read literally, this is up to several hundred long searches on a 20,736-hex map each turn.
* **How to Fix**: One backward search gives every unit its route and leaves the result of REV-008 unchanged.

#### REV-091: Objective variant

* **Scope**: §2.3.2 advance row.
* **What's Wrong**: The row describes the objective by its effect only.
* **How to Fix**: Pick the variant that moves on friendly ground.

#### REV-092: Active convoy route

* **Scope**: §2.3.2 **Sea**; `naval_and_air_ops/src/rules/convoy.rs`.
* **What's Wrong**: `route_state` is crate-private and INV-10 forbids exporting it.
* **How to Fix**: Sender and receiver are distinct powers friendly to each other, the origin port is held by a nation friendly to the sender, and the destination port by one friendly to the receiver.

### Table 3: Relitigation Findings

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |

No relitigation findings in this iteration.

### Table 4: Minor Formatting & Mechanical Quality

| ID | Severity | Contributing Lenses | Hazard Summary & Scope | Safeguard / Target Proposal | Disposition | Resolution / Invariant |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| REV-093 | 🟢 Nit | Boundary, Comprehension, Codebase Details, Implementation Readiness | **Wrong citation**: In §3.2, "that cut's design" reads as a `web_client` design that does not exist. | Cite `europe_atlantic_scenario/design.md` §3.2 by path. | ACCEPTED | Cite `docs/openspec/specs/europe_atlantic_scenario/design.md` §3.2. |
| REV-094 | 🟢 Nit | Comprehension | **Three names**: One option is called `record_rounds`, `rounds` and `--round-digests`. | Use one name. | ACCEPTED | Use `--round-digests` and `record_rounds` consistently and say once that the flag sets the option. |
| REV-095 | 🟢 Nit | Conciseness | **Repeated determinism text**: Statements about timings and batch order are made more than once. | Keep them in the serde note, INV-1 and INV-8. | ACCEPTED | State it once, in INV-1, and refer to it. |
| REV-096 | 🟢 Nit | Conciseness | **Focus fallback twice**: The `None` case is written in §2.2.3 and again under **Air**. | State the behaviour once, in §2.3.2. | ACCEPTED | Keep it in §2.3.2 only. |
| REV-097 | 🟢 Nit | Conciseness | **Restated rules**: §2.4 repeats the peace-time hold rule and the fog-of-war statement. | Delete both sentences from §2.4. | ACCEPTED | Delete the copies and refer to §2.3.2. |
| REV-098 | 🟢 Nit | Conciseness | **Doubled §2.5 opening**: The planner-error case is described twice. | Say once that only `play_power_turn` fills the last two fields. | ACCEPTED | Merge the sentences. |
| REV-099 | 🟢 Nit | Conciseness | **Shares twice**: The upkeep and refit limits are written in the rule rows and again in the shares paragraph. | Keep them in one place, marked *(tuning)*. | ACCEPTED | State each limit once. |
| REV-100 | 🟢 Nit | Conciseness | **Overloaded cells**: Production rule 3 and the advance row pack several steps into one cell, and the latter repeats the route definition. | Move both into lists and refer to **Reach**. | ACCEPTED | Move the long content of rule 3 and of the advance row into short lists under their tables. |

#### REV-093: Staff-cycle owner citation

* **Scope**: §3.2 first bullet.
* **What's Wrong**: The assignment is sound and only the pointer is wrong.
* **How to Fix**: Name the document.

#### REV-094: Digest option names

* **Scope**: §2.2.5, §2.2.6.
* **What's Wrong**: The names do not match.
* **How to Fix**: For example `record_round_digests` and `round_digests`.

#### REV-095: Determinism statements

* **Scope**: §2.2.5, §2.2.6.
* **What's Wrong**: The same sentences recur.
* **How to Fix**: Shorten the `run_batch_timed` paragraph and drop the repeats in §2.2.5 and §2.2.6.

#### REV-096: `national_focus` fallback

* **Scope**: §2.2.3, §2.3.2.
* **What's Wrong**: Two copies can drift.
* **How to Fix**: Keep the signature and source in §2.2.3 and the behaviour in §2.3.2.

#### REV-097: Rules restated in §2.4

* **Scope**: §2.4 "Binding orders" and "Caps".
* **What's Wrong**: The theatre table and the invariants already carry both rules.
* **How to Fix**: Delete the copies.

#### REV-098: §2.5 opening

* **Scope**: §2.5.
* **What's Wrong**: The same case is explained for each of two fields.
* **How to Fix**: Merge the sentences and keep the option-check and poisoned-session sentences.

#### REV-099: Candidate shares

* **Scope**: §2.3.1 rules 2 and 6 and the shares paragraph.
* **What's Wrong**: A tuned value could change in one place only.
* **How to Fix**: State all shares in the paragraph, as REV-028 requires them.

#### REV-100: Dense table cells

* **Scope**: §2.3.1 rule 3, §2.3.2 advance row.
* **What's Wrong**: Both cells are hard to follow.
* **How to Fix**: Leave a pointer in each cell and write the steps below the table.

### Clean Architectural Passes

* **Operability:** `🟢 PASS: Fast-Pass (Operability review omitted for non-containerized plan/module)`.
* **Shape (Zoom-Out, Boundary):** pure planners, turn player and one game loop are sound and not over-layered; no dependency cycle and no write path around the engine.
* **Safety of prior orders (Boundary):** the planner ignores the summary texts, so model-written text cannot steer it.
* **Grounding (Codebase Details):** the INV-4 engine methods, replay and random-stream names, executor caps and step counter, summary field shape, default decision option and version pins match the code.
* **Readiness (Implementation Readiness):** no walking skeleton is required for a module, an eval scope of `None` is justified, and every goal and invariant has one tier and one policy.
* **Operator surface (Comprehension):** the three exit codes are clear.
* **Text economy (Conciseness):** no Blocker or Major bloat, no sample code.
