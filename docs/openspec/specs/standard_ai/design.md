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

The crate has three layers:

1. **Planners.** Pure functions from a side's `FowView` to proposed actions and theatre plans.
2. **Turn player.** One function that plays the active power's turn through any `SimulationEngine`.
3. **Match runner** (native only). Plays whole AI-versus-AI games on `turn_engine`, alone or as a parallel batch, and a command-line tool that prints one summary per game.

The cut also adds a full AI-versus-AI game on the released pack `scenarios/europe_atlantic` to `crates/europe_atlantic_harness`.

Three callers use the crate: the match runner itself, `wasm_bridge` (computer opponents in the browser) and, through `wasm_bridge`, `llm_orchestrator`, which falls back to a full Standard AI turn when its language-model stages fail.

### 1.2 Problem Statement

1. Nothing in the workspace can play a turn. `turn_engine` advances a game only when a caller sends orders, so no game has yet been played from the first round to a victory with real orders.
2. `tactical_executor` moves the units of one theatre toward given objectives, but nothing chooses objectives, spends the economy or answers decisions.
3. `llm_orchestrator` has a `FallbackPolicy` seam with no full-turn implementation behind it. A fallback turn must also leave a standing-order summary, or the next turn's theatre prompts have no orders to read.
4. The released pack has 20,736 hexes and 426 ground units. No test has shown that a whole game on it ends, is deterministic, or stays legal.

### 1.3 Measurable Goals

"Recorded seeds" are the eight match seeds 1939 to 1946. "The real pack" is `scenarios/europe_atlantic`.

| ID | Goal | Measure |
| :--- | :--- | :--- |
| G-1 | Legal turns | Over every game in verification, `apply_action` never returns a validation error for an AI action and no session is poisoned. |
| G-2 | Games end | For each recorded seed, a game on the real pack ends with a victor and no error. |
| G-3 | Determinism | The same scenario and seed give the same step log and final state hash on every run, with 1 worker and with several. Replaying a game's step log without the AI gives the same hash. A 3-round game on the real pack gives the same hash on native Rust and on `wasm32`. |
| G-4 | The AI fights a war | In each recorded-seed game: every major power that is at war for 10 rounds or more commits at least one ground attack, one production order and one research investment; Poland capitulates by round 26. |
| G-5 | Fog of war | No planner or turn-player signature takes `WorldState`. Planning twice from equal inputs gives equal output. |
| G-6 | Standing orders | Every AI power turn returns a standing-order summary in the shape of §2.4, within its caps. |
| G-7 | Cost on the real pack | Native release build: median AI power turn at most 500 ms and worst at most 3 s; a 150-round game at most 10 minutes on one thread. `wasm32` under Node: median AI power turn at most 2 s. |
| G-8 | Parallel batch | A batch of the eight recorded seeds with four workers takes at most half the time of the same batch with one worker, and returns the same summaries in the same order. |

### 1.4 References & Terminology

* **Power turn:** one major power's part of a round, from turn start to `end_turn`.
* **Strategic stage:** the optional Stage 2 of a power turn, in which `turn_engine` accepts only economy and campaign actions and command reassignment.
* **Theatre:** a `TheaterBranchCommand` node of the active power's command tree, with its commander role.
* **Candidate:** an action a planner proposes. A candidate becomes an applied action only after the engine validates it.
* **Step log:** the ordered `turn_engine::ReplayStep` values that reproduce a game without the AI.
* Upstream contracts: `docs/openspec/specs/turn_engine/design.md` (turn lifecycle, caller tiers), `docs/openspec/specs/tactical_executor/design.md` (plan DTOs, executor behaviour), `docs/openspec/specs/fog_of_war/design.md` (`FowView`, `SimulationEngine`), and `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`.

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart TD
    subgraph standard_ai["crates/standard_ai"]
        strategic["Strategic planner<br/>(decisions, economy, research)"]
        theatre["Theatre planner<br/>(ground, air, naval plans)"]
        summary["Standing-order summary"]
        player["Turn player<br/>play_power_turn"]
        runner["Match runner and batch<br/>(native only)"]
        tool["standard-ai-batch<br/>(native only, feature cli)"]
    end
    view["FowView + StaticScenario + RoleTopology"] --> strategic
    view --> theatre
    strategic --> player
    theatre --> player
    strategic --> summary
    theatre --> summary
    player -->|validate_action, apply_action| engine["any SimulationEngine"]
    player -->|execute_theater_plan| executor["tactical_executor"]
    executor --> engine
    runner --> player
    runner -->|from_static_scenario, end_turn, victory_points, replay| turn_engine["turn_engine::TurnEngine"]
    tool --> runner
    harness["europe_atlantic_harness<br/>AI game on the real pack"] --> runner
    bridge["wasm_bridge (later cut)"] -.-> player
    bridge -.-> strategic
    bridge -.-> theatre
```

The planners read; the turn player writes, and only through the engine's own action interface. The runner owns the game loop, which `turn_engine` leaves to its caller.

### 2.2 Public Interface Contracts

All public functions return `Result<_, StandardAiError>` (§2.5) and never panic. All public data types derive `serde` serialization with `snake_case` field names. The one exception is a step log: `turn_engine::ReplayStep` has no serialized form, so `steps` fields are left out when a report or summary is serialized, and `wasm_bridge`, which owns the wire format, decides how steps travel.

#### 2.2.1 Planner input

`PlannerInput` borrows everything a planner may read:

| Field | Type | Meaning |
| :--- | :--- | :--- |
| `view` | `&FowView` | The view of the power's side. In the strategic stage the caller passes the engine's Stage 2 validation view as a `FowView`, because the ordinary view is frozen at turn start. |
| `scenario` | `&StaticScenario` | Map, unit catalogue, economy rules, events. |
| `role_topology` | `&RoleTopology` | Staff roles and command tree. |
| `major_power_id` | `&MajorPowerId` | The power to plan for. Must be the view's active power. |
| `match_seed` | `u64` | Seed of the AI's random streams (INV-3). |
| `prior_standing_orders` | `Option<&StandingOrderSummary>` | Orders to carry forward (§2.4). |

#### 2.2.2 `plan_strategic_turn`

`plan_strategic_turn(input: &PlannerInput) -> Result<StrategicTurnPlan, StandardAiError>`

| Field of `StrategicTurnPlan` | Type | Contract |
| :--- | :--- | :--- |
| `candidates` | `Vec<TurnAction>` | Ordered candidates: decision answers first, then economy actions by the rules of §2.3.1. Only `Campaign::RespondDecision` and `Economy` actions. At most 64. |
| `theater_directives` | `Vec<TheaterDirective>` | One per theatre of the power, in command-node order: `theater_command_id`, `role_id`, `posture` (`OperationalPosture`), `priority` (1 is highest), `main_effort: bool`. |
| `standing_orders` | `StandingOrderSummary` | §2.4. |

The function does not validate candidates against the engine. The caller validates each one and drops those the engine refuses.

#### 2.2.3 `plan_theater`

`plan_theater(input: &PlannerInput, directive: &TheaterDirective, national_focus: Option<HexCoord>) -> Result<TheaterPlanBundle, StandardAiError>`

Returns the `tactical_executor` plan for one theatre for the view's turn, by the rules of §2.3.2. `national_focus` is the power's main capture target, which air and naval theatres support. A domain with no forces in the theatre is `None` in the bundle. The bundle respects the executor's caps (128 objectives per plan, 64 waypoints, 256 units per objective) and names every assigned unit explicitly.

#### 2.2.4 `play_power_turn`

`play_power_turn<E: SimulationEngine>(engine: &mut E, options: &TurnOptions) -> Result<PowerTurnReport, StandardAiError>`

`TurnOptions`: `match_seed: u64`, `prior_standing_orders: Option<StandingOrderSummary>`.

Plays the active power's turn and returns without calling `end_turn`; the caller ends the turn. The function is generic over the engine type because `tactical_executor` needs a sized engine.

| Stage on entry | What the function does |
| :--- | :--- |
| `TurnStart` | Enters the strategic stage, plans and applies strategic candidates, leaves the strategic stage, then plans and executes every theatre. |
| `Stage2Strategic` | Plans and applies strategic candidates on top of what is already committed, leaves the strategic stage, then plans and executes every theatre. |
| `LiveExecution` | Plans and applies strategic candidates as live actions, then plans and executes every theatre. Units that have already acted are left alone by the executor. |

Rules:

* Every candidate is passed to `validate_action` first. A refused candidate is dropped and counted; it is never applied.
* After each applied action the function reads `victor()`. When the game has ended it stops and reports `match_ended: true`.
* Theatres are executed in priority order, one `execute_theater_plan` call each, with `fallback_mode: Hold` and no prior plan.
* An engine error other than a validation refusal, a poisoned session, or an executor response with `halted_error` ends the call with an error (§2.5). Actions already applied stay applied; the report is lost, so a caller that needs the step log after an error reads it from `StandardAiError::steps_applied`.

| Field of `PowerTurnReport` | Type | Meaning |
| :--- | :--- | :--- |
| `major_power_id`, `turn` | `MajorPowerId`, `u32` | Whose turn, which round. |
| `steps` | `Vec<ReplayStep>` | Everything the call committed, in order: stage changes and actions, including the executor's `applied_actions`. Never `EndTurn`. |
| `standing_orders` | `StandingOrderSummary` | §2.4. |
| `dropped_candidates` | `u32` | Candidates the engine refused. |
| `degraded_objectives` | `u32` | Objectives the executor degraded, summed over theatres. |
| `theaters_executed` | `u32` | Executor calls made. |
| `match_ended` | `bool` | The game ended during the call. |

#### 2.2.5 Match runner (native only)

`run_match(job: &MatchJob, options: &MatchOptions) -> MatchSummary`

`run_batch(jobs: &[MatchJob], options: &MatchOptions, worker_count: NonZeroUsize) -> Result<Vec<MatchSummary>, StandardAiError>`

| Type | Fields |
| :--- | :--- |
| `MatchJob` | `scenario_id: String`, `scenario: Arc<StaticScenario>`, `seed: u64` |
| `MatchOptions` | `round_limit: Option<u32>` (stop after this round), `verify_replay: bool`, `keep_steps: bool`, `record_rounds: bool` |
| `MatchSummary` | `scenario_id`, `seed`, `outcome`, `final_turn: u32`, `final_state_hash` (lower-case hex), `allied_victory_points: i64`, `axis_victory_points: i64`, `power_turns: u32`, `applied_actions: u64`, `ground_attacks: u64`, `dropped_candidates: u64`, `degraded_objectives: u64`, `capitulations: Vec<CapitulationRecord>`, `power_activity: Vec<PowerActivity>`, `replay_verified: Option<bool>`, `rounds: Option<Vec<RoundDigest>>`, `steps: Option<Vec<ReplayStep>>` |
| `MatchOutcome` | `Victory { side }`, `RoundLimitReached`, `Failed { code: StandardAiErrorCode, message: String, turn: u32, major_power_id: MajorPowerId }` |
| `CapitulationRecord` | `nation: NationId`, `turn: u32` (first round in which the public diplomacy view shows the nation as capitulated) |
| `PowerActivity` | `major_power_id`, `rounds_at_war: u32`, `ground_attacks: u64`, `production_orders: u64`, `research_investments: u64` |
| `RoundDigest` | `turn`, `allied_victory_points`, `axis_victory_points`, `applied_actions`, `ground_attacks` |

`run_match` creates a `TurnEngine` from the job, then repeats `play_power_turn` and `end_turn` for the active power until the engine reports a victor or the round limit is passed. Every power of both sides is played by the Standard AI. The standing-order summary of a power's turn is handed to that power's next turn. A failure never panics and never stops a batch: it becomes `MatchOutcome::Failed`.

A game that has no victor after the scenario's `max_rounds` plus one round is a failure (`GameDidNotEnd`); the engine's own round-limit victory check makes this unreachable unless a rule crate is broken.

With `verify_replay`, the runner replays the step log through `turn_engine::replay_from_static_scenario` and sets `replay_verified` to whether the hashes are equal. A mismatch also makes the outcome `Failed` with `ReplayMismatch`.

`run_batch` plays the jobs on `worker_count` operating-system threads and returns the summaries sorted by `(scenario_id, seed)` after all workers have finished (RSK-025). Two jobs with the same `(scenario_id, seed)` are refused before any game starts (`DuplicateJob`). The order in which workers finish never changes the result.

#### 2.2.6 Command-line tool `standard-ai-batch` (native only, feature `cli`)

| Flag | Meaning | Default |
| :--- | :--- | :--- |
| `--scenario <path>` | Scenario directory or `.openhex` archive. Required. | |
| `--seeds <list>` | Comma-separated seeds and inclusive ranges, for example `1939..1946,7`. Required. | |
| `--workers <n>` | Worker threads, at least 1. | Number of available processor threads |
| `--round-limit <n>` | Stop each game after this round. | None |
| `--verify-replay` | Replay each game's step log and compare hashes. | Off |
| `--rounds` | Include one digest per round in each record. | Off |
| `--format <text\|json>` | `text`: one line per game and a closing line with counts. `json`: one JSON array of `MatchSummary`, without step logs. | `text` |

The scenario's `scenario_id` from its metadata is the `scenario_id` of every job. Results go to standard output, diagnostics to standard error.

| Exit code | Meaning |
| :-: | :--- |
| 0 | Every game ended with a victor, or reached the requested round limit. |
| 1 | At least one game failed, or a replay did not match. The records are still printed. |
| 2 | Bad arguments, or the scenario could not be loaded. The message says what to correct. |

#### 2.2.7 Game on the real pack (`crates/europe_atlantic_harness`)

The harness gains a native-only function that loads the real pack and plays it through `run_match`, and `recorded.rs` gains the final state hash of a 3-round AI game for match seed 1939, checked on native Rust and on `wasm32`. The harness's `Cargo.toml` gains `standard_ai` and `turn_engine`. The crate's calendar sweep stays.

### 2.3 Behaviour of the Heuristics

The rules below are the contract. Numbers marked *(tuning)* are starting values held as named constants in one module; the build may change a tuning value, and records each final value in that module's documentation. Ties between equal candidates are broken first by a fixed order (identifier or hex), and by an AI random draw only where a rule says so.

"At war" means the power is belligerent and at least one other nation is one it may attack (`sim_core::can_attack_or_raid`). A "hostile hex" is a land hex owned by such a nation.

#### 2.3.1 Strategic rules, in candidate order

| # | Rule |
| :-: | :--- |
| 1 | **Decisions.** Every pending decision of the power is answered with the event's default option. |
| 2 | **Upkeep.** Ground units, port ships and air wings of the power below 70% strength *(tuning)* on hexes in supply are reinforced or repaired, weakest first, at most 16 per turn *(tuning)*. |
| 3 | **Production.** The power keeps its production queue filled to the length its available industrial capacity can work on in one turn, plus one item, and never beyond the engine's queue cap. Each new item is of the force class (ground, naval, air) that is furthest below the power's class shares at scenario start, and of the newest unlocked unit type of that class that the power can pay for. Ground units arrive at the capital or the nearest supplied own city; ships at the power's largest supplied port; air wings at a supplied own airfield. The item joins the theatre whose units are nearest to the arrival hex. |
| 4 | **Research.** A fixed share of available industrial capacity, 10% at war and 15% at peace *(tuning)*, is invested in the technology track with the lowest unlocked tier. |
| 5 | **Industry.** When the power is at war and the pack's mobilization threshold allows it, one civilian factory per turn is converted to military use while the view reports that raw materials covered last turn's industrial capacity in full. When coverage was short, the power instead develops one undeveloped deposit on an own supplied hex. |
| 6 | **Refit.** Up to 4 units per turn *(tuning)* with an older refit tier than their unit type allows, in supply and not adjacent to a spotted enemy, are refitted. |

The Standard AI never declares war, never spends on influencing a minor nation and never reassigns command (§3.3).

#### 2.3.2 Theatre rules

A theatre's **free units** are its ready ground units that do not garrison. One unit garrisons each own hex with victory points that lies within 4 hexes *(tuning)* of a hostile hex or a spotted enemy.

| Situation of the theatre | Posture | Ground objectives |
| :--- | :--- | :--- |
| Power not at war | `Hold` | Every unit holds and entrenches where it stands. |
| At war; a hostile hex within 8 hexes *(tuning)* of a unit; own strength at least 1.5 times the spotted enemy strength in that reach | `Offensive` | Up to 3 capture targets *(tuning)*: the hostile hexes in reach with the best score (victory points, capital, port or airfield, weighed against distance). Free units are split among the targets by distance. Garrisons hold and entrench. |
| As above, strength ratio from 0.8 to 1.5 | `Balanced` | One capture target, the best by the same score; the rest as above. |
| As above, strength ratio below 0.8 | `Defensive` | Units hold the own hexes nearest the enemy, victory hexes first, and entrench. |
| At war; no hostile hex in reach | `Balanced` | Free units advance along a land route toward the nearest hostile hex with victory points that land connects. Garrisons hold. With no such hex, every unit holds. |

Strength is the sum of the units' strength weighted by their effective attack and defence values from the unit catalogue. A posture given by carried-forward standing orders (§2.4) replaces the posture of this table, except that a power not at war always holds.

The power's **main effort** is the theatre whose best capture target has the highest score; that target is the `national_focus`. Equal scores are broken by an AI random draw.

**Air.** Every air wing of the theatre gets a directive each turn, because directives lapse at the owner's next turn. A power not at war stands its wings down. At war: fighters fly air superiority over the nearest capture target of their power in range, or over their own base when none is in range; tactical bombers fly close air support at that target; strategic bombers bomb the nearest hostile hex with factories in range, or else interdict around the target; naval patrol aircraft fly reconnaissance patrol. A wing with no target in range rebases to the own airfield nearest the `national_focus`.

**Sea.** A power not at war keeps its ships in port and its task forces where they are. At war: for each active convoy route it sends or receives, the power keeps one escort task force on an escort mission; for each active hostile route within reach, a power whose fleet has submarines or raiders keeps one task force on a raid mission. Task forces are assembled from port ships when one is missing. Missions are reissued each turn because they lapse. The Standard AI carries no ground units by sea and makes no landings (§3.3).

Classes of unit (fighter, tactical bomber, strategic bomber, naval patrol, submarine or raider, escort) are read from the unit catalogue's statistics, not from unit-type names, so the rules hold for any pack.

### 2.4 Standing-Order Summary

`StandingOrderSummary` has the JSON shape of `StandingDirectivesSnapshot` in `packages/agent-prompts-and-memory`, so the orchestrator can store it without conversion:

| Field | Type | Content |
| :--- | :--- | :--- |
| `side_id` | `SideId` | The power's side. |
| `major_power_id` | `MajorPowerId` | The power. |
| `turn` | `u32` | The round planned. |
| `source` | `carried_forward` or `fallback_synthesized` | `carried_forward` when `prior_standing_orders` was given for this power; else `fallback_synthesized`. The Standard AI never emits `high_command`. |
| `fallback_reason` | `Option<String>` | Copied from the prior summary when carried forward; else `None`. The orchestrator fills in its own reason. |
| `national_intent` | `String` | One or two English sentences: whether the power is at war, and the main effort with its target hex. At most 1,024 bytes. |
| `theater_directives` | list | One entry per theatre, at most 32: `theater_command_id`, `posture_guidance`, `priority`, `objectives_summary` (English, at most 1,024 bytes, naming targets by coordinates), `constraints` (at most 8 strings of at most 256 bytes). |

Carrying forward: when a prior summary for the same power is given, each theatre that has an entry in it keeps that entry's `posture_guidance` and `priority`; the objectives are planned afresh from the current view and the texts are rewritten to match. Theatres without an entry are planned by §2.3.2. A prior summary for another power, or with more entries or longer texts than the caps, is refused (`InvalidStandingOrders`).

The serialized summary is at most 16,384 bytes. The texts state only the power's own plans and facts present in its side's view.

### 2.5 Error Taxonomy

`StandardAiError` carries `code: StandardAiErrorCode`, a message for a developer, and `steps_applied: Vec<ReplayStep>` (empty for planner errors).

| Code | Raised when |
| :--- | :--- |
| `MatchEnded` | The engine already has a victor on entry. |
| `NotActivePower` | `PlannerInput.major_power_id` is not the view's active power. |
| `UnknownTheater` | A directive names a node that is not a theatre of the power. |
| `InvalidStandingOrders` | The prior summary breaks §2.4. |
| `EngineFault` | The engine returned an error that is not a validation refusal, or the session is poisoned. |
| `TacticalFault` | The executor returned an error or a response with `halted_error`. |
| `IntegerOverflow` | A checked calculation overflowed. |
| `DuplicateJob` | Two batch jobs share `(scenario_id, seed)`. |
| `GameDidNotEnd` | No victor after the last round. |
| `ReplayMismatch` | The replayed step log gave another hash. |
| `ScenarioLoad` | The tool could not load the scenario. |

### 2.6 System Invariants

* **INV-1 (CINV-1) — Pure and repeatable.** Planner output depends only on `PlannerInput`. The crate reads no clock, no environment and no thread identity when it decides, iterates only ordered collections, and uses integer arithmetic only.
* **INV-2 (CINV-1) — Replay without the AI.** The step log of a game, replayed through `turn_engine` alone, gives the game's final state hash.
* **INV-3 (CINV-1, RSK-122) — AI random streams.** Every random draw uses `sim_core::AiRngKey`, keyed by `(match_seed, turn, major_power_id, role_id, ai_step_seq)` with a draw index. Strategic planning draws under the power's high-command role (or the fixed role `standard_ai_high_command` when the topology binds none); theatre planning draws under the theatre commander's role with step numbers from 2^32 upward, which the executor, counting its own steps from 0 in 32 bits, never reaches. No draw depends on `WorldState::action_seq`.
* **INV-4 (CINV-2) — Fog of war.** Planners and the turn player read only `FowView`, `StaticScenario` and `RoleTopology`, and reach the engine only through `SimulationEngine`. No public signature of theirs names `WorldState`. The summaries hold no fact that is absent from the side's view.
* **INV-5 (CINV-4) — Legal and bounded.** The turn player applies an action only after `validate_action` accepted it, proposes at most 64 strategic candidates, makes one executor call per theatre, and returns from any entry stage. It never treats validation as proof that the session is alive: every engine error ends the call.
* **INV-6 (CINV-6) — Command tree.** The crate changes the world only through engine actions, so the command-tree invariant holds after every AI power turn.
* **INV-7 (CINV-7) — Standing orders.** Every successful strategic plan and every power-turn report holds a summary within the caps of §2.4, scoped to one power.
* **INV-8 — Deterministic batch.** `run_batch` returns the same summaries in `(scenario_id, seed)` order for every worker count (RSK-025).
* **INV-9 — `wasm32`.** The planners and the turn player compile and run on `wasm32-unknown-unknown`. The match runner, the batch and the tool are compiled for native targets only, and the `wasm32` build starts no thread.
* **INV-10 — Scope.** The cut changes no source file of an earlier crate except `crates/europe_atlantic_harness`, adds only its own crate to the root `Cargo.toml`, and changes nothing under `packages/`.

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

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/standard_ai`: planners, turn player, standing-order summary, native match runner, batch, tool.
* The AI game on the real pack in `crates/europe_atlantic_harness`, with its recorded hash.
* A correction to `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md`: the mocked staff-cycle run belongs to `web_client`, as that cut's design says.

### 3.2 Explicit Non-Goals

* **No language model, prompt or memory bank.** Memory banks and the staff cycle stay in `agent_prompts_and_memory` and `llm_orchestrator`. The mocked staff-cycle run on the real pack is TypeScript work and stays with `web_client`.
* **No TypeScript and no wire change.** Nothing under `packages/` changes and `PROTOCOL_ABI_VERSION` stays as it is. `wasm_bridge` exports this crate's types and connects the orchestrator's `FallbackPolicy` seam.
* **No asynchronous interface.** `wasm_bridge` wraps the synchronous functions.
* **No saved games.** Saving and resuming belong to `match_protocol`. The runner plays each game from its start.
* **No human-facing difficulty levels** and no learning from earlier games.
* **No new rule.** The crate uses the actions the engine already accepts.

### 3.3 Deferred Options

| Option | Why deferred | Revisit when |
| :--- | :--- | :--- |
| Declaring war and influencing minors by AI order | The pack starts wars through dated events and decisions, and a war begun by order sets no decision flag, so later decisions would contradict it. | The rule crates link orders to decision flags. |
| Choosing a non-default decision option | The default options follow history and keep all dated events reachable. | A pack wants varied campaigns, or difficulty levels arrive. |
| Sea transport and landings | Needs joint planning across a ground and a naval theatre. Without it the USA and the UK do not reach the continent by sea. | After the first playable release. |
| Moving units between theatres (`ReassignCommand`) | Theatres follow the enemy by advancing (§2.3.2), which needs no reassignment. | Theatres are seen to starve or idle in play. |
| A thread-pool crate for the batch | Standard-library threads meet G-8 without a new dependency. | Batches of hundreds of games. |
| Repairing infrastructure (`RepairInfra`) | No rule of §2.3 needs it to finish a game. | Strategic bombing is seen to decide games. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
| :-: | :--- | :--- |
| [ ] | `plan_strategic_turn` | unit |
| [ ] | `plan_theater` | unit |
| [ ] | `StandingOrderSummary` | unit |
| [ ] | `play_power_turn` | unit |
| [ ] | `run_match` | unit, probe |
| [ ] | `run_batch` | unit, probe |
| [ ] | `standard-ai-batch` | unit, probe |
| [ ] | `StandardAiError` | unit |
| [ ] | AI game on the real pack in `crates/europe_atlantic_harness` | unit, probe |
| [ ] | Recorded 3-round AI game hash in `crates/europe_atlantic_harness/src/recorded.rs` | unit |
| [ ] | `crates/standard_ai/Cargo.toml` and root `Cargo.toml` member lines | linter |
| [ ] | `docs/openspec/specs/europe_atlantic_scenario/handoff_notes.md` correction | linter |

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
| INV-1 | unit | Deterministic Assertion |
| INV-2 | unit | Deterministic Assertion |
| INV-3 | unit | Deterministic Assertion |
| INV-4 | unit | Deterministic Assertion |
| INV-5 | unit | Deterministic Assertion |
| INV-6 | unit | Deterministic Assertion |
| INV-7 | unit | Deterministic Assertion |
| INV-8 | unit | Deterministic Assertion |
| INV-9 | linter | Deterministic Assertion |
| INV-10 | linter | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

* `cargo test -p standard_ai --no-fail-fast` — planners, turn player, summary, runner, batch and tool on small scenarios built for the tests, and on the real pack for the first rounds.
* `cargo test -p europe_atlantic_harness --no-fail-fast` — a game of the first rounds on the real pack in a debug build: legality, determinism, replay, command-tree check after every power turn, and the recorded 3-round hash.
* `cargo test --release -p europe_atlantic_harness --test ai_full_game` — full 150-round games on the real pack for the recorded seeds (G-2, G-3, G-4). These tests are marked to run only in a release build, because a debug build takes too long; this command is part of every verification run of the cut.
* `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` — the 3-round hash on `wasm32` (G-3, INV-9).
* `cargo build --target wasm32-unknown-unknown -p standard_ai` — the crate builds without the native-only parts (INV-9).
* `cargo test --workspace --no-fail-fast`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings`, `cargo run -p xtask -- check`.
* INV-10: `git diff --name-only` against the cut's base lists only the paths of §3.1 and the cut's documents.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The tool works as an operator would use it | `standard-ai-batch` on the real pack with the recorded seeds, `--verify-replay`, in `text` and `json`; a bad seed list and a missing scenario path give exit code 2 with a message that says what to correct. | Agent, command line | Release build in the repository; output to a scratch directory that is deleted afterward. |
| Cost (G-7) | Median and worst AI power-turn time and whole-game time on the real pack, native release; median AI power-turn time on `wasm32` under Node for the first rounds. | Agent, command line | Local machine; timings recorded in the build's verification log. |
| Parallel batch (G-8) | Wall time of the eight-seed batch with 1 and with 4 workers, and equal output. | Agent, command line | Local machine with at least 4 processor threads. |
| The game reads as a war | From the per-round digests and capitulation records of one recorded-seed game, a reader can follow the campaign: who attacked, which nations fell and when, how the score moved. The agent writes a short account and names anything implausible. | Agent, reading tool output | No pack or engine change to improve the story; findings go to the hand-off notes. |
