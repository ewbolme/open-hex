---
sdd_cut_archetype: module
sdd_spec_id: SPEC-standard_ai
sdd_level: COMPONENT
sdd_implements: standard_ai
sdd_impl_status: NOT_STARTED
---

# `standard_ai` — Heuristic Strategic AI and Native Match Runner

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/standard_ai` is the rule-based computer player of Open-Hex. It plays one major power for one turn: it answers decisions, spends the economy, gives every theatre a plan and lets `tactical_executor` carry the plans out. It uses no language model.

**Purpose.** The Standard AI exists so that a person has an opponent worth playing on the real pack, and so that a game between two Standard AIs reads as an approximate replay of the Second World War in Europe. Believable, competent play (G-9 to G-12) is the first goal of this cut and outranks every other goal: a version that plays legal, fast, deterministic turns and a bad war has failed. The rules by which the AI plays are therefore expected to change many times, one numbered AI version per commit. Each version is judged by the gym, which is a cut of its own (`ai_gym`, `docs/openspec/specs/ai_gym/design.md`): it lets one version play another on the same simulation, scores games against history milestones and runs tournaments. §2.2.9 says what this crate owes the gym.

The crate has three layers:

1. **Planners.** Pure functions from a side's `FowView` to proposed actions and theatre plans.
2. **Turn player.** One function that plays the active power's turn through any `SimulationEngine`.
3. **Match runner.** Plays whole AI-versus-AI games on `turn_engine`, on native targets and `wasm32`. The parallel batch and the command-line tool that prints one summary per game are native only.

The cut also adds full AI-versus-AI games on the released pack `scenarios/europe_atlantic` to `crates/europe_atlantic_harness`, and changes the pack where believable play needs it (§3.1).

Three callers use the crate: the match runner itself, `wasm_bridge` (computer opponents in the browser) and, through `wasm_bridge`, `llm_orchestrator`, whose fallback seam calls the planners when its language-model stages fail (§2.2.8). The first two play whole turns through the turn player.

### 1.2 Problem Statement

1. Nothing in the workspace can play a turn. `turn_engine` advances a game only when a caller sends orders, so no game has yet been played from the first round to a victory with real orders.
2. `tactical_executor` moves the units of one theatre toward given objectives, but nothing chooses objectives, spends the economy or answers decisions.
3. `llm_orchestrator` has a `FallbackPolicy` seam with no full-turn implementation behind it. A fallback turn must also leave a standing-order summary, or the next turn's theatre prompts have no orders to read.
4. The released pack has 20,736 hexes and 426 ground units. No test has shown that a whole game on it ends, is deterministic, or stays legal.
5. The first full game of the first implementation of this cut (match seed 1939) was legal, deterministic and fast, and a bad war: Germany destroyed its own army in attacks at poor odds and never took Warsaw, France took Munich by December 1939, Germany had no ground unit left by early 1943, and the USA never left America because the AI moved nothing by sea. The goals of the first design could all be met by such a game. Nothing measured whether the war was believable or whether the AI was hard to beat.
6. No tool compares two sets of AI rules. Without one, a rule change can only be judged by eye on one game. The `ai_gym` cut supplies the tool; this cut supplies the versions it judges.

### 1.3 Measurable Goals

"Recorded seeds" are the eight match seeds 1939 to 1946. "The real pack" is `scenarios/europe_atlantic`.

| ID | Goal | Measure |
| :--- | :--- | :--- |
| G-1 | Legal turns | Over every game in verification, `apply_action` never returns a validation error for an AI action and no session is poisoned. |
| G-2 | Games end | For each recorded seed, a game on the real pack ends with a victor and no error. |
| G-3 | Determinism | The same scenario and seed give the same step log and final state hash on every run, with 1 worker and with several. Replaying a game's step log without the AI gives the same hash. A 3-round game on the real pack gives the same hash on native Rust and on `wasm32`. |
| G-4 | The AI fights a war | In each recorded-seed game: every major power that is at war for 10 rounds or more commits at least one production order and one research investment; every major power that has land contact (§1.4) in 10 rounds or more commits at least one ground attack; Poland capitulates by round 26. |
| G-5 | Fog of war | No planner or turn-player signature takes `WorldState`. Planning twice from equal inputs gives equal output. |
| G-6 | Standing orders | Every AI power turn returns a standing-order summary in the shape of §2.4, within its caps. |
| G-7 | Cost on the real pack | Native release build: median AI power turn at most 500 ms and worst at most 3 s; a 150-round game at most 10 minutes on one thread. `wasm32` under Node: median AI power turn at most 2 s. |
| G-8 | Parallel batch | A batch of the eight recorded seeds with four workers takes at most half the time of the same batch with one worker, and returns the same summaries in the same order. |
| G-9 | A believable war | The release version, playing every power of both sides on the real pack, meets each history milestone of the real pack (§2.2.7) in at least 6 of the 8 recorded-seed games, as scored by the gym. |
| G-10 | Competent play | In each recorded-seed game of the release version, every major power passes the competence checks of §2.3.3 (it does not throw its army away, it replaces losses, it spends its capacity, its attacks have support where support exists). |
| G-11 | Each version is stronger | In a gym tournament on the real pack the release version has a positive pairing margin against every earlier version that is still kept (§2.2.9). |
| G-12 | Armies cross the sea | In at least 6 of the 8 recorded-seed games, every major power that is at war for 30 rounds or more has land contact (§1.4) within 30 rounds of the first round in which it is at war with no land contact. |

**Order of the goals.** G-9 to G-12 are the purpose of the cut. G-1 to G-8 are conditions that every version must keep while it pursues them. History is steered by the scenario and strength by the AI: when a stronger AI makes the war less historical, the pack is adjusted (§3.1) and the AI is not weakened.

**No silent narrowing.** A goal from G-9 to G-12 that the release version does not meet is reported to the project's owner with its figures and stays in this table as written. The build does not reword such a goal, exempt a power from it, or move a milestone's window on its own decision.

G-4 is the floor under G-9 and G-10: it is what the first design asked for and stays as a check that every power acts at all.

The build measures G-7 early, on the largest power at war, before the heuristics are tuned. If a figure is missed, the build raises a design amendment that either caps the actions of a power turn by a fixed number or revises the goal. The crate never cuts a turn short by the clock.

### 1.4 References & Terminology

* **Power turn:** one major power's part of a round, from turn start to `end_turn`.
* **Strategic stage:** the optional Stage 2 of a power turn, in which `turn_engine` accepts only economy and campaign actions and command reassignment.
* **Theatre:** a `TheaterBranchCommand` node of the active power's command tree, with its commander role.
* **Candidate:** an action a planner proposes. A candidate becomes an applied action only after the engine validates it.
* **Step log:** the ordered `turn_engine::ReplayStep` values that reproduce a game without the AI.
* **Land contact:** a round in which the power is at war and at least one of its theatres has a hostile hex in reach by land (§2.3.2).
* **AI version:** the rules of the AI at one commit, numbered by the crate's public constant `AI_VERSION`. A commit that changes how the AI decides raises the number; one commit holds one version.
* **Doctrine:** the rules and tuning values of one AI version (§2.3), written out in `docs/openspec/specs/standard_ai/doctrine.md`.
* **Seat:** the gym's name for a process that plays the power turns of one side of a game for one AI version.
* **Simulation baseline:** the rule crates and the scenario pack that a game runs on. Two versions can only be compared on the same baseline.
* **History milestone:** a dated expectation about a game on a pack, for example that a nation capitulates within a window of rounds (§2.2.7).
* **Pairing margin:** over all games of two versions A and B in a tournament, the sum of (victory points of A's side minus victory points of B's side), with every seed played twice so that each version plays each side.
* **Release version:** the AI version at the commit that finalizes this cut.
* **High Command:** the staff role that writes a power's standing orders in the orchestrator's strategic stage.
* `CINV-` invariants and `RSK-` decisions are defined in `docs/openspec/architecture_brief.md`.
* Upstream contracts: `docs/openspec/specs/turn_engine/design.md` (turn lifecycle, caller tiers), `docs/openspec/specs/tactical_executor/design.md` (plan DTOs, executor behaviour), `docs/openspec/specs/fog_of_war/design.md` (`FowView`, `SimulationEngine`), and `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`.

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    subgraph standard_ai["crates/standard_ai"]
        strategic["Strategic planner<br/>plan_strategic_turn<br/>(decisions, economy, research)"]
        directives["Directive planner<br/>plan_theater_directives<br/>(postures, priorities, focus)"]
        theatre["Theatre planner<br/>plan_theater<br/>(ground, air, naval plans)"]
        summary["Standing-order summary"]
        player["Turn player<br/>play_power_turn"]
        runner["Match runner<br/>run_match"]
        batch["Parallel batch<br/>run_batch, run_batch_timed<br/>(native only)"]
        tool["standard-ai-batch<br/>(native only, feature cli)"]
    end
    view["FowView + StaticScenario + RoleTopology"] --> strategic
    view --> directives
    view --> theatre
    directives -->|directive, national_focus| theatre
    directives --> summary
    strategic --> player
    directives --> player
    theatre --> player
    player -->|validate_action, apply_action| engine["any SimulationEngine"]
    player -->|execute_theater_plan| executor["tactical_executor"]
    executor --> engine
    runner --> player
    runner -->|from_static_scenario, end_turn, victory_points, replay| turn_engine["turn_engine::TurnEngine"]
    batch --> runner
    tool --> batch
    harness["europe_atlantic_harness<br/>AI game on the real pack"] --> runner
    bridge["wasm_bridge (later cut)"] -.-> player
    bridge -.-> strategic
    bridge -.-> directives
    bridge -.-> theatre
```

The runner owns the game loop, which `turn_engine` leaves to its caller.

### 2.2 Public Interface Contracts

All public functions return `Result<_, StandardAiError>` (§2.5) and never panic. The one exception to the return type is `run_match`, which always returns a `MatchSummary` and reports a failure in `outcome`.

The data types a caller receives or stores derive `serde` serialization with `snake_case` field names: `StrategicTurnPlan`, `TheaterDirectivePlan`, `TheaterDirective`, `TheaterOrders`, `StandingOrderSummary`, `PowerTurnReport`, `TurnOptions`, `MatchOptions`, `MatchSummary` and its parts, `TimedMatch`, `MatchTimings` (INV-1), and `StandardAiErrorCode`. `PlannerInput`, `MatchJob` and `StandardAiError` do not. A step log has no serialized form (`turn_engine::ReplayStep`), so `steps` fields are left out when a report or summary is serialized, and `wasm_bridge`, which owns the wire format, decides how steps travel.

#### 2.2.1 Planner input

`PlannerInput` borrows everything a planner may read:

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `view` | `&FowView` | The view of the power's side. In the strategic stage the caller passes the engine's Stage 2 validation view as a `FowView`, because the ordinary view is frozen at turn start; a caller behind the orchestrator's fallback seam passes the view the seam gives it (§2.2.8). |
| `scenario` | `&StaticScenario` | Map, unit catalogue, economy rules, events. |
| `role_topology` | `&RoleTopology` | Staff roles and command tree. |
| `major_power_id` | `&MajorPowerId` | The power to plan for. Must be the view's active power. |
| `match_seed` | `u64` | Seed of the AI's random streams (INV-3). |
| `prior_standing_orders` | `Option<&StandingOrderSummary>` | High Command orders that may bind posture and priority (§2.4). |

#### 2.2.2 `plan_strategic_turn` and `plan_theater_directives`

`plan_strategic_turn(input: &PlannerInput) -> Result<StrategicTurnPlan, StandardAiError>`

| Field of `StrategicTurnPlan` | Type | Contract |
| :--- | :--- | :--- |
| `candidates` | `Vec<TurnAction>` | Ordered candidates: decision answers first, then economy actions by the rules of §2.3.1. Only `Campaign::RespondDecision` and `Economy` actions. At most 64. |

The function does not validate candidates against the engine. The caller validates each one and drops those the engine refuses.

`plan_theater_directives(input: &PlannerInput) -> Result<TheaterDirectivePlan, StandardAiError>`

| Field of `TheaterDirectivePlan` | Type | Contract |
| :--- | :--- | :--- |
| `theater_directives` | `Vec<TheaterDirective>` | One per theatre of the power, in command-node order: `theater_command_id`, `role_id`, `posture` (`OperationalPosture`), `priority` (an integer from 1 to 5, ties allowed), `main_effort: bool`. A theatre with no bound commander takes as `role_id` an identifier derived from its command-node identifier, which is not a role of the power. |
| `national_focus` | `Option<HexCoord>` | The power's main capture target (§2.3.2). |
| `standing_orders` | `StandingOrderSummary` | §2.4. |

`priority` is 1 for the main-effort theatre; 2 for other theatres with a hostile hex in reach; 3 for theatres that advance with no hostile hex in reach; 4 for theatres of a power at war that hold; and 5 for every theatre of a power not at war. These rules are read in order and the first that matches applies. A bound High Command entry (§2.4) replaces the computed value.

#### 2.2.3 `plan_theater`

`plan_theater(input: &PlannerInput, directive: &TheaterDirective, national_focus: Option<HexCoord>) -> Result<TheaterOrders, StandardAiError>`

| Field of `TheaterOrders` | Type | Contract |
| :--- | :--- | :--- |
| `plan` | `Option<TheaterPlanBundle>` | The `tactical_executor` plan for one theatre for the view's turn, by the rules of §2.3.2. `None` when the theatre has no order to give; the executor's hold fallback then covers it. |
| `garrison_actions` | `Vec<TurnAction>` | One `EntrenchUnit` action per garrison of the theatre (§2.3.2). |

The turn player validates and applies the garrison actions before the theatre's executor call; an outside caller does the same.

`plan_theater` follows the posture of the directive it is given; a power not at war still holds. `national_focus` is the power's main capture target; its source is `TheaterDirectivePlan.national_focus`, and a caller that holds no focus passes `None`. Only the air rules use it, and only in a theatre with no ground units (§2.3.2); the sea rules ignore it. A domain with no forces in the theatre is `None` in the bundle. The bundle respects the executor's caps (128 objectives per plan, 64 waypoints, 256 units per objective) and names every assigned unit explicitly; §2.3.2 says what a theatre that only holds gets and what happens to units beyond the caps.

#### 2.2.4 `play_power_turn`

`play_power_turn<E: SimulationEngine>(engine: &mut E, options: &TurnOptions) -> Result<PowerTurnReport, StandardAiError>`

`TurnOptions`: `match_seed: u64`, `prior_standing_orders: Option<StandingOrderSummary>`.

Plays the active power's turn and returns without calling `end_turn`; the caller ends the turn. The function is generic over the engine type because `tactical_executor` needs a sized engine. It runs these steps:

1. Check the options and that the game has no victor (`MatchEnded`). Every check of what the caller passed happens here, before any engine change.
2. Enter the strategic stage.
3. Call `plan_strategic_turn` on the current view (the Stage 2 validation view while in the strategic stage), then validate and apply its candidates in order.
4. Leave the strategic stage if it is open.
5. Call `plan_theater_directives` on the view as it now stands, so that directives, national focus and summary reflect a war or an alignment that a decision has just brought.
6. Take the theatres in priority order and then by command-node identifier. For each, plan it with `plan_theater`, validate and apply its `garrison_actions`, and execute its `plan`. Every theatre plan reads the view of step 5, so that each duty of §2.3.2 keeps one owner; the executor follows the live view while it runs.
7. Return the report.

The stage on entry changes these steps only as follows:

| Stage on entry | Difference |
| :--- | :--- |
| `TurnStart` | None. |
| `Stage2Strategic` | Step 2 is skipped; candidates are applied on top of what is already committed. |
| `LiveExecution` | Steps 2 and 4 are skipped; candidates are applied as live actions. Units that have already acted are left alone by the executor. |

Rules:

* Every candidate is passed to `validate_action` first. A refused candidate is dropped and counted; it is never applied.
* After each applied action the function reads `victor()`. When the game has ended it applies nothing more, executes no further theatre and reports `match_ended: true`. If this happens in step 3, step 4 is skipped, because the engine refuses to leave the stage after a victory, and step 5 reads `active_fow_view` so that the report still holds a summary.
* Each theatre gets one `execute_theater_plan` call, with the `plan` of its orders (also when it is `None`), `fallback_mode: Hold` and no prior plan.
* An engine error other than a validation refusal, or an executor response with `halted_error`, ends the call with an error (§2.5); the function treats every such engine error as final for the call. Actions already applied stay applied; the report is lost, so a caller that needs the step log after an error reads it from `StandardAiError::steps_applied`.
* When an error arises while the strategic stage is open, the function tries `finish_stage2` once before it returns the error. If the attempt succeeds, the caller can still call `end_turn`, and that stage change is part of `steps_applied`.
* After an engine error other than a validation refusal, the function makes no other engine call than that attempt. It does not ask whether the session is poisoned: only the runner, which holds a `TurnEngine`, confirms that with `is_poisoned`.

| Field of `PowerTurnReport` | Type | Meaning |
| :--- | :--- | :--- |
| `major_power_id`, `turn` | `MajorPowerId`, `u32` | Whose turn, which round. |
| `steps` | `Vec<ReplayStep>` | Everything the call committed, in order: stage changes and actions, including the executor's `applied_actions`. Never `EndTurn`. |
| `standing_orders` | `StandingOrderSummary` | §2.4. |
| `dropped_candidates` | `u32` | Candidates the engine refused. |
| `degraded_objectives` | `u32` | Objectives the executor degraded, summed over theatres. |
| `theaters_executed` | `u32` | Executor calls made. |
| `units_without_orders` | `u32` | Units beyond the executor's caps, which got no order (§2.3.2), summed over theatres. |
| `match_ended` | `bool` | The game ended during the call. |
| `land_contact` | `bool` | The power was at war and at least one theatre had a hostile hex in reach when step 5 ran (§1.4). |

#### 2.2.5 Match runner

`run_match(job: &MatchJob, options: &MatchOptions) -> MatchSummary`

`run_batch(jobs: &[MatchJob], options: &MatchOptions, worker_count: NonZeroUsize) -> Result<Vec<MatchSummary>, StandardAiError>` (native only)

`run_batch_timed(jobs: &[MatchJob], options: &MatchOptions, worker_count: NonZeroUsize) -> Result<Vec<TimedMatch>, StandardAiError>` (native only)

| Type | Fields |
| :--- | :--- |
| `MatchJob` | `scenario_id: String`, `scenario: Arc<StaticScenario>`, `seed: u64` |
| `MatchOptions` | `round_limit: Option<u32>` (see below), `verify_replay: bool`, `keep_steps: bool`, `record_rounds: bool` |
| `MatchSummary` | `scenario_id`, `seed`, `outcome`, `final_turn: Option<u32>`, `final_state_hash: Option<String>` (lower-case hex), `allied_victory_points: Option<i64>`, `axis_victory_points: Option<i64>`, `power_turns: u32`, `applied_actions: u64`, `ground_attacks: u64`, `dropped_candidates: u64`, `degraded_objectives: u64`, `capitulations: Vec<CapitulationRecord>`, `power_activity: Vec<PowerActivity>`, `replay_verified: Option<bool>`, `rounds: Option<Vec<RoundDigest>>`, `steps: Option<Vec<ReplayStep>>` |
| `MatchOutcome` | `Victory { side }`, `RoundLimitReached`, `Failed { code: StandardAiErrorCode, message: String, turn: Option<u32>, major_power_id: Option<MajorPowerId> }` |
| `CapitulationRecord` | `nation: NationId`, `turn: u32` (first round in which the public diplomacy view shows the nation as capitulated) |
| `PowerActivity` | `major_power_id`, `rounds_at_war: u32`, `rounds_with_land_contact: u32` (§1.4), `ground_attacks: u64`, `production_orders: u64`, `research_investments: u64` |
| `RoundDigest` | `turn`, `allied_victory_points`, `axis_victory_points`, `applied_actions`, `allied_ground_attacks`, `axis_ground_attacks`, `capitulations: Vec<NationId>` (nations that fell in that round) |
| `TimedMatch` | `summary: MatchSummary`, `timings: MatchTimings` |
| `MatchTimings` | `power_turn_median_micros: u64`, `power_turn_worst_micros: u64`, `total_micros: u64` |

`run_match` creates a `TurnEngine` from the job, then repeats `play_power_turn` and `end_turn` for the active power until the engine reports a victor or the round limit is passed. This is the only game loop of the cut, and it runs on native targets and on `wasm32`. Every power of both sides is played by the Standard AI. The runner passes no prior standing orders, so every runner turn is planned from the situation. A failed game never panics and never stops a batch: it becomes `MatchOutcome::Failed`. The counters of a failed game hold what was counted up to the failure. A job whose engine cannot be created fails with `EngineFault`. `power_activity` holds one entry per major power of the scenario, in identifier order.

With `round_limit` N the game stops at the start of the first power turn of round N + 1, after the last `end_turn` of round N; the final state hash and the victory points are read there.

`final_turn` is the round in which the game ended; a game stopped by `round_limit` N has `final_turn` N. `final_turn`, `final_state_hash` and both victory-point totals are absent when no engine exists or the session is unusable.

A game that has no victor after the scenario's `max_rounds` plus one round is a failure (`GameDidNotEnd`); the engine's own round-limit victory check makes this unreachable unless a rule crate is broken.

With `verify_replay`, the runner replays the step log through `turn_engine::replay_from_static_scenario` and sets `replay_verified` to whether the hashes are equal. A replay that ends in an error counts as a mismatch. A mismatch leaves `replay_verified` false and makes the outcome `Failed` with `ReplayMismatch`.

`run_batch` plays the jobs on operating-system threads, as many as the smaller of `worker_count` and the number of jobs, and returns the summaries sorted by `(scenario_id, seed)` after all workers have finished (RSK-025, INV-8). Two jobs with the same `(scenario_id, seed)` are refused before any game starts (`DuplicateJob`). A worker that cannot start or that stops abnormally makes the batch return an error with the code `WorkerFailed`.

`run_batch_timed` plays the jobs as `run_batch` does and also times each game; `run_batch` returns the same summaries without timings. `MatchTimings` is what the tool's `--timings` prints (INV-1); `total_micros` covers the game and leaves out replay verification.

#### 2.2.6 Command-line tool `standard-ai-batch` (native only, feature `cli`)

| Flag | Meaning | Default |
| :--- | :--- | :--- |
| `--scenario <path>` | Scenario directory or `.openhex` archive. Required. | |
| `--seeds <list>` | Comma-separated seeds and inclusive ranges, for example `1939..1946,7`. Required. | |
| `--workers <n>` | Worker threads, at least 1. | Number of available processor threads |
| `--round-limit <n>` | Stop each game after this round. | None |
| `--verify-replay` | Replay each game's step log and compare hashes. | Off |
| `--round-digests` | Set `MatchOptions.record_rounds`: include one digest per round in each record. | Off |
| `--timings` | Print to standard error, per game, its `MatchTimings` (§2.2.5): the median and worst wall time of an AI power turn and the game's total wall time. Each line names the scenario and the seed. | Off |
| `--format <text\|json>` | `text`: readable lines, described below. `json`: one JSON array of `MatchSummary`, without step logs. | `text` |

The scenario's `scenario_id` from its metadata is the `scenario_id` of every job. Results go to standard output, diagnostics to standard error. Timings are kept apart from the results (INV-1).

A seed list may name at most 4,096 games, counted before any range is expanded. A duplicate seed, a range whose end is below its start, or a list over the limit gives exit code 2 with a message that names the entry.

A `text` line carries the scenario identifier, seed, outcome (the winning side, `round limit reached`, or `failed` with the error code, its message and, when known, the round and power), final round, both victory-point totals, the final state hash and, with `--verify-replay`, `replay ok` or `replay MISMATCH`. When a failed game has no final values (§2.2.5), the line prints `no result` in place of the final round, the totals and the hash. Round digests are printed as indented lines under their game; a digest line shows the round, both scores, both attack counts and the nations that fell. The closing line counts games, victories per side, games stopped at the round limit and failures. Example line: `europe_atlantic seed 1939: allies win in round 150, VP 640 to 410, hash 3f9a..., replay ok`.

| Exit code | Meaning |
| :-: | :--- |
| 0 | Every game ended with a victor, or reached the requested round limit. |
| 1 | At least one game failed, or a replay did not match; the records are still printed. Also a batch stopped by `WorkerFailed`: the message goes to standard error and no records are printed. |
| 2 | Bad arguments, or the scenario could not be loaded. The message says what to correct. |

#### 2.2.7 Game on the real pack (`crates/europe_atlantic_harness`)

The harness gains a native-only function that loads the real pack and plays it through `run_match`, and `recorded.rs` gains the final state hash of a 3-round AI game for match seed 1939. Native Rust and `wasm32` both produce that hash with `run_match` and `round_limit` 3; on `wasm32` the test loads the embedded `recorded::PACK_ARCHIVE` and calls `run_match` itself. The harness's `Cargo.toml` gains `standard_ai` and `turn_engine`. The crate's calendar sweep stays.

**History milestones of the real pack.** The harness holds the milestones of `europe_atlantic` as a data file in the gym's milestone format, `crates/europe_atlantic_harness/history/milestones.toml`, and a release-build test that plays the eight recorded-seed games with the current version on every seat and has the gym's library score them (G-9, G-10, G-12). A round starts 14 days after the one before it; round 1 starts on 1 September 1939.

| ID | Milestone | Rounds | In history |
| :--- | :--- | :--- | :--- |
| H-1 | Poland capitulates | 2 to 5 | Round 3, early October 1939 |
| H-2 | The Netherlands and Belgium capitulate | 19 to 26 | Rounds 19 and 20, May 1940 |
| H-3 | France capitulates | 20 to 30 | Round 22, June 1940 |
| H-4 | The United Kingdom never capitulates and the Axis never holds London | whole game | |
| H-5 | The Axis holds Minsk and Kiev | at round 65 | Both taken by round 51; held until 1943 to 1944 |
| H-6 | The USSR never capitulates and the Axis never holds Moscow | whole game | |
| H-7 | The Axis victory-point total peaks | between rounds 40 and 90, at 150% of its starting total or more | Late 1942 |
| H-8 | The Allies hold Kiev again | from some round between 85 and 125 | Round 110, November 1943 |
| H-9 | Italy capitulates | 95 to 125 | Round 106, September 1943 |
| H-10 | The Axis holds Paris at round 100 and the Allies hold it at round 140 | | Liberated in round 131, August 1944 |
| H-11 | Germany capitulates | 130 to 150 | Round 149, May 1945 |
| H-12 | The Allies win | end of game | |

The milestones are approximate on purpose: they ask for the shape of the war, not its dates. They belong to the pack, so a change to them is a change to this table and to the data file together, decided under the rule of §1.3 against silent narrowing.

#### 2.2.8 Use through the orchestrator's fallback seam

This is for `wasm_bridge`, which does the wiring. `play_power_turn` is for callers that own the whole turn (the match runner, computer opponents in the browser). The orchestrator owns stage entry, the action log, theatre execution and `end_turn`, so its seam uses the planners:

* **Strategic call:** `plan_strategic_turn` and then `plan_theater_directives` on the view the seam passes, with the match seed supplied by the bridge, which holds the match. The summary returned here is provisional and may lag a war that a decision starts in the same turn.
* **Theatre call:** at the first theatre call of a turn, `plan_theater_directives` on the current view; then, in every theatre call, `plan_theater` for that theatre from that result and that view. Of the `TheaterOrders` it returns, an outside caller validates and applies the `garrison_actions` before the theatre's executor call, which runs the `plan` (§2.2.3).
* A bridge that cannot decode a prior summary passes none.
* The seed crosses the boundary as `MatchSeedHex`; the bridge converts it.

The present seam returns only a plan bundle for a theatre, so `garrison_actions` reach the engine only if the bridge applies them; until `wasm_bridge` does, garrisons under the seam are left out of objectives and, under an `Offensive` or `Balanced` ground plan, are not entrenched. The one-owner-per-duty rule of §2.3.2 is guaranteed within one `plan_theater_directives` result and the view it read, so the bridge should derive all theatre calls of a turn from one such result. Both limits are recorded for `wasm_bridge` in this cut's hand-off notes (§3.1).

The guarantee that directives are derived after the candidates are applied holds for `play_power_turn` only.

#### 2.2.9 What this crate owes the gym

The gym (`ai_gym`) builds a seat for an AI version from the content of `crates/standard_ai/src` at a git revision, laid over the gym's own simulation baseline (the crate's manifest comes from the baseline), and plays versions against each other. For that to work across versions, this crate keeps four promises:

* **Version number.** The crate exports `AI_VERSION: u32`. Every commit that changes how the AI decides (a rule, a tuning value, an order of evaluation) raises it by one and is titled `ai(standard_ai): version N`, with one line per changed rule. A commit that changes no decision (a refactoring, a document, a test) leaves it alone. Version 1 is the first implementation, whose play §1.2 describes; it stays available to the gym as the weakest reference.
* **Stable entry point.** A seat plays a power turn only through `play_power_turn` and `TurnOptions` (§2.2.4). Their signatures and the meaning of their fields do not change between versions; a change to them is a design amendment of this cut and of `ai_gym` together.
* **A version stands alone.** Everything that decides lives under `crates/standard_ai/src`. A version reads no file at run time and no environment, so the directory at a revision is the whole version (INV-1).
* **A log of versions.** `docs/openspec/specs/standard_ai/versions.md` gets one entry per version: what changed in the doctrine, the simulation baseline it was judged on, its history milestones met out of 8 games, its pairing margin against the previous version, and its cost figures. `doctrine.md` beside it always describes the current version in full.

**Candidates.** Anyone may propose a version as a branch that changes only files under `crates/standard_ai/src` and the two documents above, leaves the signatures of §2.2 and every invariant of §2.6 intact, and passes `cargo test -p standard_ai`. The gym judges a candidate exactly as it judges a version of this branch. A candidate becomes the next version when it meets G-11 against the current version and does not meet fewer history milestones; the owner of this cut merges it and gives it the next number.

### 2.3 Behaviour of the Heuristics

The rules below are the contract. Numbers marked *(tuning)* are starting values held as named constants in one module; the build may change a tuning value, and records each final value in that module's documentation. Ties are broken by a fixed order (identifier, then hex); a rule that names an AI random draw uses the draw in place of the fixed order.

"At war" means the power is belligerent and at least one other nation is one it may attack (`sim_core::can_attack_or_raid`). A "hostile hex" is a land hex owned by such a nation. An "own hex" is owned by the power or by a minor nation the power controls; a hex of another power of the same side is friendly, not own.

#### 2.3.1 Strategic rules, in candidate order

**Capacity.** At war, upkeep, research, industry and refit together spend at most 40% *(tuning)* of the power's available industrial capacity. A conversion or a mine (rule 5) is proposed only when its cost fits in that share. The production queue (rule 3) is sized from the capacity they leave.

| # | Rule |
| :-: | :--- |
| 1 | **Decisions.** Every pending decision of the power is answered with the event's default option. |
| 2 | **Upkeep.** Ground units, port ships and air wings of the power below 70% strength *(tuning)* on hexes in supply are reinforced or repaired, weakest first. |
| 3 | **Production.** The power keeps its production queue filled, as listed under this table. |
| 4 | **Research.** A fixed share of available industrial capacity, 10% at war and 15% at peace *(tuning)*, is invested in the technology track with the lowest unlocked tier among the tracks below their highest tier. When every track is at its highest tier, no research is proposed. |
| 5 | **Industry.** When the power is at war and the pack's mobilization threshold allows it, one civilian factory per turn is converted to military use while the view reports that raw materials covered last turn's industrial capacity in full. When coverage was short, the power instead develops one undeveloped deposit on an own supplied hex. |
| 6 | **Refit.** Units with an older refit tier than their unit type allows, in supply and not adjacent to a spotted enemy, are refitted. |

Rule 3, production:

* The queue is filled to the length the power's available industrial capacity can work on in one turn (at war, the capacity left by the capacity rule), counting only items that can get the engine's full per-item spending for a turn, plus one item, and never beyond the engine's queue cap.
* Each new item is of the force class (ground, air, naval) that is furthest below its target share of the power's current forces, counted as the ground units, air wings and ships the power owns in the view together with the items already in its production queue; items proposed earlier in the same plan count as queued when the next item's class is chosen. The target shares are ground 60%, air 20% and naval 20% *(tuning)*.
* A class is skipped when the power has no type of that class it can pay for, no supplied port (naval) or airfield (air) of its own, or no theatre that commands fewer than 128 units of the class.
* The item is of the costliest unit type of that class whose requirements the view shows as met (technology tier, manpower, materials), ties by unit-type identifier.
* Ground units arrive at the capital or the nearest supplied own city; ships at the power's largest supplied port; air wings at a supplied own airfield.
* The item joins the theatre, among those that command fewer than 128 units of its class, whose units are nearest to the arrival hex.

Of the 64 candidates, decisions come first and are limited only by the total; upkeep takes at most 16 *(tuning)*, production at most 24, research 1, industry 1 and refit at most 4 *(tuning)*. A rule's candidates beyond its share are not proposed.

The Standard AI never declares war, never spends on influencing a minor nation and never reassigns command (§3.3).

#### 2.3.2 Theatre rules

A **ready** unit has not acted this turn and has movement left. A **garrison** is the unit that already stands on an own hex with victory points within 4 hexes *(tuning)* of a hostile hex or a spotted hostile ground unit, one for each such hex; no unit marches to an empty victory hex to garrison it. Garrisons are kept out of every objective and get an `EntrenchUnit` action instead (§2.2.3). A theatre's **free units** are its ready ground units that do not garrison.

**One owner per duty.** The garrison of a victory hex belongs to the theatre of the unit that stands on it. The escort or raid duty of a convoy route belongs to the theatre that commands the task force it is given to or, when no task force at sea is free for it, the port ships assembled for it (see **Sea** below). Ties go to the lower command-node identifier.

**Reach and strength ratio.** A hostile hex is in reach of a theatre when a land route of at most 8 hexes *(tuning)* leads to it from one of the theatre's ground units, over land the power may enter and hostile land, so a hostile hex across water is never in reach. Capture targets are chosen only among hostile hexes in reach. The strength ratio is own strength over enemy strength: own strength is that of the theatre's ground units that have such a route to a hostile hex, and enemy strength is that of the spotted hostile ground units within 8 hexes *(tuning)* of the theatre's units, counted by distance.

| Situation of the theatre | Posture | Ground objectives |
| :--- | :--- | :--- |
| Power not at war | `Hold` | Every unit holds and entrenches where it stands. |
| At war; a hostile hex in reach; strength ratio at least 1.5 *(tuning)*, or no spotted hostile ground unit within 8 hexes | `Offensive` | Up to 3 capture targets *(tuning)*: the hostile hexes in reach with the best score (victory points, capital, port or airfield, weighed against distance). Free units are split among the targets by distance. Garrisons hold and entrench. |
| As above, strength ratio at least 0.8 *(tuning)* and below 1.5 | `Balanced` | One capture target, the best by the same score; the rest as above. |
| As above, strength ratio below 0.8 | `Defensive` | Free units hold the own hexes nearest the enemy, victory hexes first, and entrench. |
| At war; no hostile hex in reach | `Balanced` | Free units advance toward one shared target, as listed under this table. Garrisons hold. |

Advance, the last row:

* The shared target is the hostile hex with victory points nearest to the theatre's units by a land route of any length over the same land as in **Reach**.
* Each turn the theatre planner itself traces such a route from each free unit to that target, and the unit's intermediate objective is the point of its own route at most 12 hexes *(tuning)* ahead of it.
* Units with the same point share one objective, of a kind that the executor moves toward on friendly ground.
* A unit with no land route to the target holds; with no such target, every unit holds.

Strength is the sum of the units' strength weighted by their effective attack and defence values from the unit catalogue. A binding High Command entry (§2.4) replaces the posture of this table, except that a power not at war always holds. Under a bound posture the ground objectives follow that posture: `Offensive` and `Balanced` use capture targets in reach when there are any (up to 3 and 1 respectively) and otherwise the advance rule (the last row); `Defensive` and `Hold` use their own rows.

The power's **main effort** is the theatre whose best capture target has the highest score; that target is the `national_focus`. Equal scores are broken by an AI random draw. With no capture target there is no main effort and `national_focus` is `None`.

**Units without orders.** A theatre in which every ground unit only holds where it stands gets no ground objectives of its own; the executor's hold fallback covers it. In a bundle that also carries air or naval orders, this takes a ground plan with the `Hold` posture and no objectives, because the executor gives ground units no order when only the ground sub-plan is absent. Otherwise units are given objectives in order of distance to the enemy, nearest first, up to the caps of §2.2.3, and air wings in identifier order. Units beyond the caps get no order that turn and are counted in `PowerTurnReport.units_without_orders`.

**Air.** Each air wing of the theatre, up to the caps, gets one order each turn, because directives lapse at the owner's next turn. A power not at war stands every wing down. At war the order is:

| Wing class | With a target in range | No target in range, a hop available | Neither |
| :--- | :--- | :--- | :--- |
| Fighter | Air superiority over the target | Rebase one hop | Air superiority over its own base |
| Tactical bomber | Close air support at the target | Rebase one hop | Stand down |
| Strategic bomber | Strategic bombing of the nearest hostile hex with factories in range, else interdiction around the target in range | Rebase one hop | Stand down |
| Naval patrol | Reconnaissance patrol around its own base | Reconnaissance patrol around its own base; no rebase | Reconnaissance patrol around its own base |

The target is the nearest capture target of the wing's own power. In a theatre with no ground units it is the `national_focus` instead or, when `plan_theater` is given none, the nearest capture target of the power that the view shows. For a strategic bomber a hostile hex with factories in range also counts as a target in range.

A hop is a rebase to an own supplied airfield within the wing's ferry range that is strictly closer to the target than its base, the closest to the target first. With no such airfield, or no target at all, no hop is available and the wing stays. A wing that rebases gets no other order that turn.

**Sea.** A power not at war keeps its ships in port and its task forces where they are. At war: for each active convoy route it sends or receives, the power keeps one escort task force on an escort mission; for each active hostile route within reach, a power whose fleet has submarines or raiders keeps one task force on a raid mission. A hostile route is in reach when one of its sea zones has a hex within 24 hexes *(tuning)* of a port where the power holds ships or of the position of one of its task forces. These duties are handed out anew every turn, so the planner needs no memory of them. Routes are taken in identifier order, and each duty goes to the free task force of the power at sea that is nearest to the route, at any distance, ties by task-force identifier. A task force is free for a duty when it has no duty yet this turn, holds at least one ship suitable for that duty and has a sea route to the convoy route. Only when the power has no free task force at sea is one assembled from port ships, at the nearest port that holds suitable ships and has a sea route to the convoy route. Suitable ships are, for an escort duty, ships of the escort class and, for a raid, submarines or raiders. For a task force that is not in or next to a sea zone of its convoy route, the planner itself traces the sea route to the nearest such zone and each turn orders the task force to a sea hex on that sea route within the executor's guidance distance; the task force gets the convoy mission in the first turn in which it is in range. A task force assembled this turn gets its first order next turn. Missions are reissued each turn because they lapse. The sea rules ignore `national_focus`. The Standard AI carries no ground units by sea and makes no landings (§3.3).

Classes of unit (fighter, tactical bomber, strategic bomber, naval patrol, submarine or raider, escort) are read from the unit catalogue's statistics, not from unit-type names, so the rules hold for any pack.

#### 2.3.3 Competence checks

G-10 is measured per major power and per game from the referee record of the gym, which sees the whole game. The thresholds are tuning values: they start from these figures and the versions log records every change with its reason.

| ID | Check | Measure |
| :--- | :--- | :--- |
| C-1 | It does not throw its army away | For a power that makes 20 ground attacks or more: over the game, the enemy ground strength destroyed in its own turns is at least 75% of the ground strength it loses in its own turns; and in no 10 consecutive rounds does it lose more than 40% of its ground strength in its own turns. |
| C-2 | It spends what it has | Over the power's rounds at war while it holds its capital, at most 20% of its available industrial capacity is left unspent. |
| C-3 | Its attacks have support | For a power that owns a tactical bomber wing: at least 25% of its ground attacks are made with close air support, counted over the rounds in which one of its bombers may fly. |
| C-4 | Its army has orders | Over the power's rounds at war, at most 5% of its ground units are left without orders (§2.2.4, `units_without_orders`). |
| C-5 | It holds what matters | The power loses none of its own victory hexes to an enemy while a ground unit of its own stands unused (without orders, or holding a hex with no enemy within 8 hexes) within 4 hexes of that victory hex. |

Version 1 fails C-1 (Germany) and is the reference for what these checks must catch.

### 2.4 Standing-Order Summary

`StandingOrderSummary` has the JSON shape of `StandingDirectivesSnapshot` in `packages/agent-prompts-and-memory`, so the orchestrator can store it without conversion:

| Field | Type | Content |
| :--- | :--- | :--- |
| `side_id` | `SideId` | The power's side. |
| `major_power_id` | `MajorPowerId` | The power. |
| `turn` | `u32` | The round planned. |
| `source` | `high_command`, `carried_forward` or `fallback_synthesized` | The Standard AI reads all three and emits only the last two: `carried_forward` when a High Command summary bound at least one theatre this turn, else `fallback_synthesized`. |
| `fallback_reason` | `Option<String>` | The Standard AI always leaves it empty; the bridge or the orchestrator writes it. An empty value is serialized as `null`, never left out. At most 256 bytes. |
| `national_intent` | `String` | One or two English sentences: whether the power is at war, and the main effort with its target hex. At most 1,024 bytes. |
| `theater_directives` | `Vec` of the entries below | One entry per theatre, at most 32. |

| Field of an entry | Type | Content |
| :--- | :--- | :--- |
| `theater_command_id` | `CommandNodeId` | The theatre. |
| `posture_guidance` | `OperationalPosture` | The theatre's posture. |
| `priority` | `u8` | 1 to 5 (§2.2.2). |
| `objectives_summary` | `String` | The theatre's objectives, in English. At most 256 bytes. |
| `constraints` | `Vec<String>` | Always empty in this release. |

In `national_intent` and `objectives_summary` a theatre is named by its command-node identifier and a target by its coordinates, with the place name added when the scenario's static data has one for the hex. An `objectives_summary` reads, for example: `Offensive. Capture (152, 37) Warsaw and (149, 40). Hold 2 victory hexes.`

**Binding orders.** A prior summary is a hint and never an error. It binds a theatre's posture and priority only when its `source` is `high_command` and the current round is from its `turn` to 3 rounds *(tuning)* after it. Any other summary, including one for another power, is treated as absent, and the theatre is planned from the situation by §2.3.2, which also says when a bound posture does not apply.

The planner reads only `major_power_id`, `turn`, `source` and, per entry, `theater_command_id`, `posture_guidance` and `priority`; it ignores the texts. An entry that names no theatre of the power, or has a priority outside 1 to 5, is ignored, as are entries beyond the first 32. A bound theatre's objectives are planned afresh from the current view and the texts are written to match. A summary that the Standard AI returned never binds, so the 3-round window needs the caller to pass the High Command summary again each turn. A caller that stores only the latest summary gets one bound turn. Keeping High Command orders for the window is left to `llm_orchestrator` and `wasm_bridge`; this cut changes nothing under `packages/`.

**Caps.** A text is cut at a character boundary to its cap. An `objectives_summary` that cannot name all targets names the highest-scored ones and ends with the count of the rest. With these caps the serialized summary stays under 16,384 bytes.

### 2.5 Error Taxonomy

`StandardAiError` carries `code: StandardAiErrorCode`, a message for a developer, `steps_applied: Vec<ReplayStep>` and `stage_on_return: Option<TurnExecutionStage>`. Only `play_power_turn` fills the last two; in an error that a planner function returns to its own caller they are empty and `None`. `stage_on_return` is `LiveExecution` when the `finish_stage2` attempt of §2.2.4 succeeded, and `None` when that attempt failed or was not made; a `play_power_turn` error with `None` says in its message that the session may be unusable. All option checks happen before the first engine change (§2.2.4). A poisoned session cannot be recovered.

| Code | Raised when |
| :--- | :--- |
| `MatchEnded` | The engine already has a victor on entry. |
| `NotActivePower` | `PlannerInput.major_power_id` is not the view's active power. |
| `UnknownTheater` | A directive names a node that is not a theatre of the power. |
| `EngineFault` | The engine returned an error that is not a validation refusal, or the runner found the session poisoned. |
| `TacticalFault` | The executor returned an error or a response with `halted_error`. |
| `IntegerOverflow` | A checked calculation overflowed. |
| `DuplicateJob` | Two batch jobs share `(scenario_id, seed)`. |
| `GameDidNotEnd` | No victor after the last round. |
| `ReplayMismatch` | The replayed step log gave another hash, or the replay ended in an error. |
| `ScenarioLoad` | The tool could not load the scenario. |
| `WorkerFailed` | A batch worker could not start or stopped abnormally. |

### 2.6 System Invariants

* **INV-1 (CINV-1) — Pure and repeatable.** Planner output depends only on `PlannerInput`. The crate reads no environment and no thread identity when it decides, iterates only ordered collections, and uses integer arithmetic only. It reads the clock only to fill `MatchTimings` (§2.2.5), never to decide. No AI turn is shortened by elapsed time. `MatchTimings` is not deterministic, and wall-clock time never enters a `MatchSummary`, which stays deterministic.
* **INV-2 (CINV-1) — Replay without the AI.** The step log of a game, replayed through `turn_engine` alone, gives the game's final state hash.
* **INV-3 (CINV-1, RSK-122) — AI random streams.** Every random draw uses `sim_core::AiRngKey`, keyed by `(match_seed, turn, major_power_id, role_id, ai_step_seq)` with a draw index. Strategic planning, including the main-effort draw of `plan_theater_directives`, draws under the power's high-command role (or the fixed role `standard_ai_high_command` when the topology binds none); theatre planning draws under the theatre commander's role (for a theatre with no bound commander, the derived identifier of §2.2.2, which is not a role of the power) with step numbers from 2^32 upward, which the executor, counting its own steps from 0 in 32 bits, never reaches. No draw depends on `WorldState::action_seq`.
* **INV-4 (CINV-2) — Fog of war.** Planners and the turn player read only `FowView`, `StaticScenario` and `RoleTopology`, and reach the engine only through `SimulationEngine`. No public signature of theirs names `WorldState`. To decide, the turn player and the runner's loop call only these `SimulationEngine` methods: `static_scenario`, `role_topology`, `turn`, `active_power`, `active_side_id`, `stage`, `victor`, `active_fow_view`, `stage2_validation_view`, `begin_stage2`, `finish_stage2`, `validate_action`, `apply_action` (the loop also calls `end_turn`). They never call `fow_view` for a named side, `theater_fow_slice`, `render_slice`, the observer methods, `turn_event_log` or `combat_reports`, and never decide on `state_hash`. The runner reads `state_hash` and the public diplomacy of the active view only to fill its summary. The summaries hold no fact that is absent from the side's view, apart from the place names of the scenario's static data.
* **INV-5 (CINV-4) — Legal and bounded.** The turn player validates each action before it applies it, keeps to the candidate cap of §2.2.2 and the call rules of §2.2.4, and returns from any entry stage. Validation is never proof that the session is alive. After an error of the turn player the engine accepts `end_turn`, unless the session is poisoned, the `finish_stage2` attempt of §2.2.4 failed or the game has a victor.
* **INV-6 (CINV-6) — Command tree.** The crate changes the world only through engine actions, so the command-tree invariant holds after every AI power turn.
* **INV-7 (CINV-7) — Standing orders.** Every successful `plan_theater_directives` result and every power-turn report holds a summary within the caps of §2.4, scoped to one power, with theatre priorities from 1 to 5. A theatre's posture is re-planned from the situation every turn unless a High Command summary at most 3 rounds old binds it (a power not at war always holds), and no content of a prior summary can make an AI turn fail.
* **INV-8 — Deterministic batch.** `run_batch` returns the same summaries in `(scenario_id, seed)` order for every worker count (RSK-025).
* **INV-9 — `wasm32`.** The planners, the turn player and `run_match` compile and run on `wasm32-unknown-unknown`, so the game loop exists once. `run_batch`, `run_batch_timed`, their threads and the tool are compiled for native targets only, and the `wasm32` build starts no thread and reads no clock.
* **INV-10 — Scope.** Outside `crates/standard_ai` the cut changes `crates/europe_atlantic_harness`, the pack `scenarios/europe_atlantic` (§3.1), and an earlier rule crate only to correct a simulation fault that a game has shown (§3.1); it adds only its own crate to the root `Cargo.toml` and changes nothing under `packages/`. Every change to an earlier crate or to the pack is listed in this cut's hand-off notes with the game that showed the fault and the test that now covers it in the owning crate.

### 2.7 External Versions

The cut calls no external service and adds no third-party crate that the workspace does not already pin. Threads come from the Rust standard library.

| Dependency | Version | Source |
| :--- | :--- | :--- |
| Rust toolchain | 1.100.1 | `rust-toolchain.toml` |
| `serde`, `thiserror`, `clap` (feature `cli` only) | workspace pins | root `Cargo.toml` |

### 2.8 Trust Boundaries

* The planners and the turn player are Tier 1 callers of `turn_engine` (its design §2.7): engine trait only.
* The match runner is a Tier 2 caller: it may construct a `TurnEngine`, read `is_poisoned` and `victory_points`, and replay. Production code of this crate never calls `TurnEngine::world`.
* The tool reads only the scenario path it is given and writes only to its output streams.
* Untrusted inputs are the prior standing-order summary (it may be model-written), the tool's arguments and the scenario path.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/standard_ai`: planners, turn player, standing-order summary, match runner, batch, tool.
* The AI game on the real pack in `crates/europe_atlantic_harness`, with its recorded hash.
* A correction to `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`, so that it names the owner of the mocked staff-cycle run given in §3.2.
* This cut's hand-off notes, `docs/openspec/specs/standard_ai/handoff_notes.md`, which take the findings of §4.3.3 and the two limits of §2.2.8 for `wasm_bridge`.
* The root `Cargo.toml` member lines for the new crate, and `Cargo.lock`.
* `AI_VERSION`, `docs/openspec/specs/standard_ai/doctrine.md` and `docs/openspec/specs/standard_ai/versions.md` (§2.2.9).
* The history milestones of the real pack and the release-build test that scores them (§2.2.7).
* **Movement of armies by sea**, both to a friendly coast and as an opposed landing (§2.3.2). The first design deferred it and so left the USA and the United Kingdom unable to reach the continent.
* **Changes to the pack `scenarios/europe_atlantic` that believable play needs:** corrections to the start position and to numbers that make the historical course impossible under competent play, and history aids in the form the scenario schema already allows (dated or conditional events that add forces, change morale or supply, or grant bonuses, such as reserves that appear near threatened cities). The scenario design's statement that balance is not a goal is withdrawn by an amendment to `docs/openspec/specs/europe_atlantic_scenario/design.md` in this cut. Each change names the milestone or check it serves and is judged by the gym on the eight recorded seeds before and after.
* **Corrections of simulation faults.** When a game shows a rule crate doing something its own design does not say, or something no player could accept, the fault is corrected before any further AI version is judged, because every comparison of versions rests on the simulation. A fault in a crate of this machine's cuts (`naval_and_air_ops`, the pack, the harness) or in an earlier rule crate is corrected here with a test in the owning crate; a fault in a crate another machine is working on (`campaign_and_events`, `turn_engine`, `match_protocol`) is reported to its owner with the evidence and is not changed here. A change that adds a rule, rather than correcting one, is a feature and goes through its own design.

### 3.2 Explicit Non-Goals

* **No language model, prompt or memory bank.** Memory banks and the staff cycle stay in `agent_prompts_and_memory` and `llm_orchestrator`. The mocked staff-cycle run on the real pack is TypeScript work and stays with `web_client`, as `docs/openspec/specs/europe_atlantic_scenario/design.md` §3.2 says.
* **No TypeScript and no wire change.** Nothing under `packages/` changes and `PROTOCOL_ABI_VERSION` stays as it is. `wasm_bridge` exports this crate's types and connects the orchestrator's `FallbackPolicy` seam.
* **No asynchronous interface.** `wasm_bridge` wraps the synchronous functions.
* **No saved games.** Saving and resuming belong to `match_protocol`. The runner plays each game from its start.
* **No human-facing difficulty levels** and no learning from earlier games.
* **No new engine action.** The AI uses the actions the engine already accepts. Where a game shows that an action is missing, that is a feature for its owning crate with a design of its own (§3.1).
* **No script of history in the AI.** The AI decides from the view it is given. It holds no dates, no nation names and no list of historical moves; history comes from the pack's events, start position and numbers.

### 3.3 Deferred Options

| Option | Why deferred | Revisit when |
| :--- | :--- | :--- |
| Declaring war and influencing minors by AI order | The pack starts wars through dated events and decisions, and a war begun by order sets no decision flag, so later decisions would contradict it. | The rule crates link orders to decision flags. |
| Choosing a non-default decision option | The default options follow history and keep all dated events reachable. | A pack wants varied campaigns, or difficulty levels arrive. |
| Moving units between theatres (`ReassignCommand`) | Theatres follow the enemy by advancing (§2.3.2), which needs no reassignment. | Theatres are seen to starve or idle in play. |
| A thread-pool crate for the batch | Standard-library threads meet G-8 without a new dependency. | Batches of hundreds of games. |
| Repairing infrastructure (`RepairInfra`) | No rule of §2.3 needs it to finish a game. | Strategic bombing is seen to decide games. |
| Building new military factories (`BuildMilitaryFactory`) | Conversion of civilian factories covers wartime industry in this release. | Games show powers with idle raw materials. |
| Returning damaged or idle task forces to port | Ships are repaired when in port (§2.3.1, rule 2). | Fleets are seen to waste away at sea. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
|---|---|---|
| [ ] | `plan_strategic_turn` | unit |
| [ ] | `plan_theater_directives` | unit |
| [ ] | `plan_theater` returning `TheaterOrders` | unit |
| [ ] | `StandingOrderSummary` | unit |
| [ ] | `play_power_turn` | unit |
| [ ] | `run_match` | unit, probe |
| [ ] | `run_batch` | unit, probe |
| [ ] | `run_batch_timed` | unit, probe |
| [ ] | `standard-ai-batch` | unit, probe |
| [ ] | `StandardAiError` | unit |
| [ ] | AI game on the real pack in `crates/europe_atlantic_harness` | unit, probe |
| [ ] | Recorded 3-round AI game hash in `crates/europe_atlantic_harness/src/recorded.rs` | unit |
| [ ] | `crates/standard_ai/Cargo.toml` and root `Cargo.toml` member lines | linter |
| [ ] | `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md` correction | linter |
| [ ] | `docs/openspec/specs/standard_ai/handoff_notes.md` | linter |
| [ ] | `AI_VERSION` | unit |
| [ ] | `docs/openspec/specs/standard_ai/doctrine.md` | linter |
| [ ] | `docs/openspec/specs/standard_ai/versions.md` | linter, probe |
| [ ] | `crates/europe_atlantic_harness/history/milestones.toml` | unit |
| [ ] | History and competence test on the real pack in `crates/europe_atlantic_harness` | unit |
| [ ] | Movement of armies by sea | unit, probe |
| [ ] | Changes to `scenarios/europe_atlantic` | unit, probe |
| [ ] | `docs/openspec/specs/europe_atlantic_scenario/design.md` amendment | linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| G-1 | unit | Deterministic Assertion |
| G-2 | unit | Deterministic Assertion |
| G-3 | unit | Deterministic Assertion |
| G-4 | unit | Deterministic Assertion |
| G-5 | unit | Deterministic Assertion |
| G-6 | unit | Deterministic Assertion |
| G-7 | probe | Manual / Live Check |
| G-8 | probe | Manual / Live Check |
| G-9 | unit | Deterministic Assertion |
| G-10 | unit | Deterministic Assertion |
| G-11 | probe | Manual / Live Check |
| G-12 | unit | Deterministic Assertion |
| INV-1 | unit | Deterministic Assertion |
| INV-2 | unit | Deterministic Assertion |
| INV-3 | unit | Deterministic Assertion |
| INV-4 | unit | Deterministic Assertion |
| INV-5 | unit | Deterministic Assertion |
| INV-6 | unit | Deterministic Assertion |
| INV-7 | unit | Deterministic Assertion |
| INV-8 | unit | Deterministic Assertion |
| INV-9 | unit | Deterministic Assertion |
| INV-10 | linter | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

* `cargo test -p standard_ai --no-fail-fast` — planners, turn player, summary, runner and batch on small scenarios built for the tests, and on the real pack for the first rounds. These tests include:
  * An advance on a target more than 16 hexes away around a concave coast (§2.3.2).
  * Fault injection in the turn player, each case that leaves the session usable ending with a successful `end_turn`.
  * A small wartime economy that still completes units under the capacity rule (§2.3.1).
  * Fog of war (INV-4): a wrapper engine that fails on a forbidden call (the executor's own `state_hash` call is allowed), and a canary in which two games that differ only in enemy units no unit of the side can see give equal plans and summaries.
* `cargo test -p standard_ai --features cli --no-fail-fast` — the same, and the command-line tool.
* `cargo test -p europe_atlantic_harness --no-fail-fast` — a game of the first rounds on the real pack in a debug build: legality, determinism, replay, command-tree check after every power turn, and the recorded 3-round hash.
* `cargo test --release -p europe_atlantic_harness --test ai_full_game` — full 150-round games on the real pack. The test plays the eight recorded-seed games once, as one batch with replay verification and as many workers as the machine has processor threads, and checks every full-game goal (G-2, G-3, G-4) on that one result; seed 1939 is played a second time for the repeat-run check. These tests are marked to run only in a release build, because a debug build takes too long; this command is part of every verification run of the cut. A second release-build test in the same crate has the gym's library play the eight recorded-seed games with the current version on every seat and score them: each history milestone of §2.2.7 met in at least 6 games (G-9), every competence check of §2.3.3 passed by every major power in every game (G-10), and the land-contact rule of G-12. Its budget is 30 minutes on the build machine, and a run over budget is handled like a G-7 miss (§1.3).
* `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` — the 3-round hash on `wasm32` (G-3, INV-9).
* `cargo build --target wasm32-unknown-unknown -p standard_ai` — the crate builds without the native-only parts (INV-9).
* `cargo test --workspace --no-fail-fast`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings`, `cargo run -p xtask -- check`. The workspace commands follow the repository's existing verification practice, in which `xtask` is part of the workspace and `cargo run -p xtask -- check` is its own gate.
* Unit tests of this crate cover the interface, the invariants and the doctrine's principles (§2.3), on small scenarios. They do not pin the tables and tuning values of one AI version, so that a new version does not have to rewrite them; the rules of a version are judged by the gym (G-9 to G-12).
* INV-10: `git diff --name-only` against the cut's base lists only the paths of §3.1 and the cut's documents, and every path outside `crates/standard_ai` and the harness appears in the hand-off notes.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The tool works as an operator would use it | `standard-ai-batch` on the real pack with the recorded seeds, `--verify-replay`, in `text` and `json`; a bad seed list and a missing scenario path give exit code 2 with a message that says what to correct. | Agent, command line | Release build in the repository; output to a scratch directory that is deleted afterward. |
| Cost (G-7) | Median and worst AI power-turn time and whole-game time on the real pack, native release, from `--timings` with `--workers 1`; median AI power-turn time on `wasm32` under Node for the first rounds, from a scratch Node program that is not added to the repository. | Agent, command line | Local machine; timings recorded in the build's verification log. |
| Parallel batch (G-8) | Wall time of the eight-seed batch with 1 and with 4 workers, and equal output. | Agent, command line | Local machine with at least 4 processor threads. |
| The game reads as a war | For each AI version: front-line pictures of one recorded-seed game at the dates of the milestones, drawn from the gym's referee record, and a short account of the campaign that names anything implausible. Each implausible thing is traced to the AI's rules, the pack or a rule crate and handled under §3.1. | Agent, reading gym output and pictures | Pictures and scratch output are deleted after the entry in `versions.md` is written. |
| Each version is stronger (G-11) | A gym tournament on the real pack between the new version, its predecessor and version 1: eight recorded seeds, both seatings. The table of pairing margins and history milestones goes into `versions.md`. | Agent, command line | Local machine; seats built by the gym from committed revisions only. |
| A thinking opponent | After the release version is fixed, a few rounds of the real pack are played against a side whose orders are written by a language model through the orchestrator's mock provider, to see how the AI answers moves it would not make itself. This belongs to the `web_client` playtest and is recorded here as its input. | Agent | Mock provider only; no paid call. |
| The standing orders fit their consumer | One standing-order summary emitted by the tool's library is passed through the validator of `packages/agent-prompts-and-memory` and accepted. | Agent, command line | A scratch Node program that is not added to the repository. |
