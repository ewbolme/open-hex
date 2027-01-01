---
sdd_cut_archetype: module
sdd_spec_id: SPEC-ai_gym
sdd_level: COMPONENT
sdd_implements: ai_gym
sdd_impl_status: NOT_STARTED
sdd_depends_on: standard_ai
---

# `ai_gym` — Referee, Seats, History Scoring and Tournaments for AI Versions

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/ai_gym` is the tool that judges versions of the Standard AI. It is native-only tooling for the people and agents who work on the AI; no game client uses it.

A game in the gym has three parties. The **referee** holds the one authoritative game and decides what happened. Two **seats** each play the power turns of one side for one AI version. A seat is either a separate process built from a committed revision of `crates/standard_ai`, or the gym's own build of the AI running inside the referee's process. Because each seat is its own program, any two committed versions can play each other, including versions written on another machine.

From each game the referee keeps a **record** of what an observer of the whole map would see. The gym scores records against a pack's **history milestones**, computes **competence measures** for every power, and runs **tournaments** that print one table per set of versions.

The crate has a library, which `crates/europe_atlantic_harness` uses in tests, and a command-line tool, `ai-gym`.

### 1.2 Problem Statement

1. The Standard AI's purpose is believable, competent play (`docs/openspec/specs/standard_ai/design.md`, G-9 to G-12). Its own runner plays one version against itself and reports a victor, scores and a few counts. That cannot say whether a rule change made the AI stronger, and it records nothing about where the front was or how armies were spent.
2. The rules of the AI will change many times, one numbered version per commit. Comparing two versions needs both in one game, but a program links one version of a crate.
3. A second machine is to propose versions without touching the first machine's working tree. A version therefore has to be something a tool can fetch and build by itself.
4. A comparison is only meaningful when both versions run on the same rule crates and scenario pack. Nothing detects today that they do not.

### 1.3 Measurable Goals

"The real pack" is `scenarios/europe_atlantic`. "Recorded seeds" are the match seeds 1939 to 1946.

| ID | Goal | Measure |
| :--- | :--- | :--- |
| G-1 | Any two versions can play | A game with a process seat for each of two different revisions of `crates/standard_ai` that keep the stable entry point (§2.7) ends with a victor on the real pack. |
| G-2 | The referee decides | Every step that enters the game is validated by the referee's engine before it is applied. After every power turn both seats hold the referee's state hash. A seat that sends a refused step, a step for a power of the other side, a wrong hash, malformed output or nothing within the time limit forfeits, and the record names it. |
| G-3 | Repeatable | The same seats, scenario, seed and seating give the same record on every run and for every worker count, timings aside. A game between the in-process seat on both sides equals, step for step, the game of the same build played through process seats. |
| G-4 | History score | For a record and a milestone file (§2.4), the gym reports for each milestone whether it was met and in which round, and the number met. Scoring the same record twice gives the same report. |
| G-5 | Competence measures | For each major power of a record the gym reports the measures of §2.3.2 and, when the milestone file holds thresholds, whether each check passed. |
| G-6 | Tournament | For two or more entries and a list of seeds the gym plays every pair of entries on every seed in both seatings, plus every entry against itself, and prints one table: per pair the pairing margin, wins by side, forfeits, and per entry the milestones met in self-play. |
| G-7 | No interference | Building a seat from a revision reads the repository and writes only under the gym's work directory. It never changes the caller's working tree, index, branches or stash. Any revision the repository can name, a fetched remote branch included, can be an entry. |
| G-8 | Cost | On the real pack a game through two process seats takes at most three times the wall time of the same game in process. A tournament of two entries on the eight recorded seeds, 24 games, finishes within 45 minutes on a machine with 12 processor threads, seat builds excluded. |

### 1.4 References & Terminology

* **Revision:** anything `git rev-parse` resolves in the repository: a commit, a branch, a remote branch, a tag.
* **AI version:** the rules of the Standard AI at one commit, numbered by `standard_ai::AI_VERSION`.
* **Entry:** one contestant of a game or tournament: a name and a way to get a seat for it (§2.2.5).
* **Seat:** what plays the power turns of one side in one game for one entry.
* **Simulation baseline:** the rule crates and the tooling of the gym's own source tree, and the scenario pack named on the command line. Every seat of a run is built on the one baseline (§2.6).
* **Seating:** which entry plays the Allies and which the Axis.
* **Step:** one `turn_engine::ReplayStep`: open the strategic stage, close it, one action, or end the turn.
* **Pairing margin:** over all games between entries A and B in a tournament, the sum of (victory points of A's side minus victory points of B's side). Every seed is played in both seatings, so a side's advantage in the pack cancels out.
* **Forfeit:** the end of a game by a seat's fault (G-2).

## 2. Architecture, Interfaces & System Invariants

### 2.1 High-Level Architecture

```mermaid
flowchart LR
    tool["ai-gym (command line)"] --> tournament["Tournament scheduler"]
    tournament --> referee["Referee: one authoritative TurnEngine per game"]
    referee -- "steps, hashes" --> allies["Seat: Allies"]
    referee -- "steps, hashes" --> axis["Seat: Axis"]
    allies -. "process seat: JSON lines on stdin/stdout" .- seatbin["ai-gym seat, built from a revision"]
    referee --> record["Game record"]
    record --> history["History score"]
    record --> competence["Competence measures"]
    builder["Seat builder: git worktree + cargo"] --> seatbin
```

* **Referee.** Owns the `TurnEngine` of the game. For each power turn it asks the seat of the active power's side to play, validates and applies the returned steps, ends the turn, tells both seats what was applied, and compares hashes. It reads the whole world to fill the record. It makes no decision for any power.
* **Seat.** Keeps its own engine in step with the referee's by applying every step it is told, and plays a power turn with `standard_ai::play_power_turn` when asked. A seat is a replica: it has no authority.
* **Seat builder.** Produces a seat program for a revision (§2.6).
* **Record, history score, competence measures.** Pure functions of what the referee saw.
* **Tournament scheduler.** Plays games on worker threads, one game per thread, and assembles the table in a fixed order.

The crate depends on `standard_ai` (for `play_power_turn`, `TurnOptions`, `PowerTurnReport` and `AI_VERSION` only), `turn_engine`, `fog_of_war`, `sim_core` and `scenario_schema`. It does not use `standard_ai::run_match`, so that the AI's own runner and the gym's referee stay independent checks of each other. It is not built for `wasm32`.

### 2.2 Public Interface Contracts

#### 2.2.1 Library: seats

`trait Seat` has three operations:

| Operation | Contract |
| :--- | :--- |
| `describe(&self) -> SeatDescription` | `SeatDescription { entry_name: String, ai_version: u32, scenario_bundle_hash: String, protocol: u32 }`. Read once before the game. |
| `observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault>` | The seat applies steps that others caused, in order, and returns its state hash (lower-case hex). |
| `play_power_turn(&mut self) -> Result<SeatTurn, SeatFault>` | The seat plays the active power's turn on its own engine and returns `SeatTurn { steps: Vec<ReplayStep>, report: PowerTurnReport, state_hash: String }`. The steps never include the end of the turn. |

`InProcessSeat::new(entry_name, scenario: Arc<StaticScenario>, seed: u64) -> Result<Self, GymError>` is the seat for the gym's own build of the AI.

`ProcessSeat::spawn(entry_name, program: &Path, scenario_path: &Path, seed: u64, turn_timeout: Duration) -> Result<Self, GymError>` starts `program seat` and speaks the protocol of §2.5. Dropping it ends the process.

`SeatFault { kind: SeatFaultKind, message: String }` with kinds `RefusedStep`, `ForeignStep`, `HashMismatch`, `Protocol`, `Timeout`, `Exited`, `AiError`.

#### 2.2.2 Library: games

`play_game(job: &GameJob, allies: &mut dyn Seat, axis: &mut dyn Seat, options: &GameOptions) -> GameRecord`

| Type | Fields |
| :--- | :--- |
| `GameJob` | `scenario_id: String`, `scenario: Arc<StaticScenario>`, `seed: u64` |
| `GameOptions` | `round_limit: Option<u32>`, `keep_steps: bool`, `snapshot_every: Option<u32>` (rounds between map snapshots) |

The referee's loop, per power turn:

1. Read the active power and its side. Ask that side's seat to play.
2. Apply the returned steps to the referee's engine one at a time, each action validated first. A step the engine refuses, an end-of-turn step, or an action when the seat's side is not active is a fault of that seat.
3. Compare the seat's hash with the referee's.
4. Fill the record from the world (§2.3).
5. Unless the game has a victor, end the turn on the referee's engine.
6. Tell the playing seat the end-of-turn step, and the other seat all steps of the turn including it; compare both hashes with the referee's.

The game ends with a victor, at the round limit, or with a forfeit. Before the first turn the referee checks that both seats report the gym's protocol number and the scenario's bundle hash; a seat that does not is at fault before any step is played. `play_game` never panics; every failure becomes an outcome in the record.

#### 2.2.3 Library: scoring

`score_history(record: &GameRecord, expectations: &Expectations) -> HistoryScore`

`measure_competence(record: &GameRecord) -> Vec<PowerCompetence>`

`check_competence(measures: &[PowerCompetence], thresholds: &CompetenceThresholds) -> Vec<CompetenceResult>`

`load_expectations(path: &Path) -> Result<Expectations, GymError>` reads a milestone file (§2.4).

| Type | Fields |
| :--- | :--- |
| `HistoryScore` | `milestones: Vec<MilestoneResult>`, `met: u32`, `total: u32` |
| `MilestoneResult` | `id: String`, `met: bool`, `round: Option<u32>` (the round that decided it, when one did), `note: String` (one plain sentence, for example "Poland capitulated in round 9, after the window 2 to 5") |
| `PowerCompetence` | `major_power_id`, and the measures of §2.3.2 |
| `CompetenceResult` | `major_power_id`, `check: String`, `passed: bool`, `value: i64`, `limit: i64`, `applies: bool` |

#### 2.2.4 Library: tournaments

`run_tournament(plan: &TournamentPlan, worker_count: NonZeroUsize) -> Result<TournamentTable, GymError>`

| Type | Fields |
| :--- | :--- |
| `TournamentPlan` | `scenario_path: PathBuf`, `seeds: Vec<u64>`, `entries: Vec<Entry>`, `options: GameOptions`, `expectations: Option<Expectations>`, `turn_timeout: Duration`, `record_dir: Option<PathBuf>` |
| `TournamentTable` | `pairings: Vec<PairingResult>`, `self_play: Vec<SelfPlayResult>`, `games: Vec<GameLine>` |
| `PairingResult` | `first: String`, `second: String`, `games: u32`, `pairing_margin: i64` (first minus second), `wins_first: u32`, `wins_second: u32`, `forfeits_first: u32`, `forfeits_second: u32`, `valid: bool` |
| `SelfPlayResult` | `entry: String`, `ai_version: u32`, `games: u32`, `allied_wins: u32`, `axis_wins: u32`, `milestones_met: Vec<MilestoneTally>` (per milestone, in how many games), `competence_failures: u32` |
| `GameLine` | `allies: String`, `axis: String`, `seed: u64`, `outcome`, `final_round`, both victory-point totals, `history_met: Option<u32>` |

For entries E1..En the games are: every unordered pair on every seed in both seatings, and every entry against itself on every seed. A pairing with a forfeit or a diverged game is `valid: false`: its margin is printed but proves nothing, and the table says so. Pairings are listed in the order of the entries, games by `(allies, axis, seed)`. The table is the same for every worker count (G-3).

With `record_dir`, each game's record is written there as `<allies>__<axis>__<seed>.json`.

#### 2.2.5 Command-line tool `ai-gym`

An **entry** is written `name=source` or just `source`, where `source` is one of: `self` (the in-process seat of the gym's own build), a path to a seat program, or `rev:<revision>` (a seat the gym builds first, §2.6). Without a name, the name is the source text.

| Command | What it does |
| :--- | :--- |
| `ai-gym play --scenario <path> --seeds <list> --allies <entry> --axis <entry>` | Plays one game per seed with that seating and prints one line per game, or the records. |
| `ai-gym tournament --scenario <path> --seeds <list> --entry <entry> --entry <entry> ...` | Plays the games of §2.2.4 and prints the table. One entry gives self-play only. |
| `ai-gym score --milestones <file> <record>...` | Scores saved records again, for example after a milestone file changed. |
| `ai-gym build --rev <revision>` | Builds the seat program for a revision and prints its path. |
| `ai-gym seat --scenario <path> --seed <n>` | Serves one game as a seat over standard input and output (§2.5). Started by the gym, not by people. |

| Flag | Commands | Meaning | Default |
| :--- | :--- | :--- | :--- |
| `--seeds <list>` | play, tournament | Comma-separated seeds and inclusive ranges, as `standard-ai-batch` reads them. | Required |
| `--milestones <file>` | play, tournament, score | Milestone file (§2.4). Adds the history score and the competence checks. | None |
| `--workers <n>` | play, tournament | Games played at once. | Processor threads |
| `--round-limit <n>` | play, tournament | Stop each game after this round. | None |
| `--turn-timeout-seconds <n>` | play, tournament | Time a process seat has for one reply. | 300 |
| `--record-dir <dir>` | play, tournament | Write each game's record there. | None |
| `--snapshot-every <n>` | play, tournament | Put a map snapshot into the record every n rounds. | None |
| `--format <text\|json\|markdown>` | play, tournament, score | `markdown` prints the tournament table as a Markdown table for the versions log. | `text` |
| `--work-dir <dir>` | tournament, play, build | Where seats are built and kept. | `target/ai-gym` under the repository |

| Exit code | Meaning |
| :-: | :--- |
| 0 | Every game ended with a victor or at the round limit. |
| 1 | A game ended by forfeit or divergence, or a seat could not be built; what was played is still printed. |
| 2 | Bad arguments, or the scenario or milestone file could not be loaded. The message says what to correct. |

Results go to standard output and diagnostics to standard error. A seat's own standard error is passed through with the entry's name in front of each line.

### 2.3 The Game Record

#### 2.3.1 Content

| Part | Fields |
| :--- | :--- |
| Header | `scenario_id`, `scenario_bundle_hash`, `seed`, `allies: SeatDescription`, `axis: SeatDescription`, `gym_protocol` |
| Result | `outcome` (`Victory { side }`, `RoundLimitReached`, `Forfeit { side, fault }`, `Diverged { side }`, `EngineFailure { message }`), `final_round`, `final_state_hash`, both victory-point totals |
| Rounds | One row per round: both victory-point totals, and one `PowerRound` per major power |
| `PowerRound` | `at_war: bool`, `land_contact: bool` (from the seat's report), `ground_units: u32`, `ground_strength: u64` (sum of unit strength in basis points), `air_wings: u32`, `ships: u32`, `own_turn_ground_strength_lost: u64`, `own_turn_enemy_ground_strength_destroyed: u64`, `ground_attacks: u32`, `supported_ground_attacks: u32` (with close air support or shore bombardment), `units_without_orders: u32`, `capacity_available: i64`, `capacity_unspent: i64`, `dropped_candidates: u32`, `degraded_objectives: u32`, `holds_capital: bool`, `tactical_bombers: u32`, `bombers_may_fly: bool` |
| Events | `capitulations: Vec<{ nation, round }>`, `control_changes: Vec<{ hex, name, round, from_side, to_side }>` for every hex with victory points, and `lost_with_idle_unit: Vec<{ hex, round, major_power_id }>` (a victory hex lost while a ground unit of its owner stood within 4 hexes without orders or with no enemy within 8 hexes) |
| Optional | `steps` (with `keep_steps`), `snapshots: Vec<{ round, owners: Vec<i16>, controllers: Vec<Option<MajorPowerId>>, ground_units: Vec<{ hex, nation }> }>` |

Strength lost and destroyed in a power's own turn are the differences of ground strength by side across that power turn, taken from the combat reports of the turn. Capacity figures are read from the economy state before and after the power's strategic stage. A figure the engine cannot supply is left out of the record by an amendment of this design, not estimated.

The record is JSON with a fixed field order. It holds no wall-clock time; timings are printed to standard error by the tool.

#### 2.3.2 Competence measures

Per major power over one record:

| Measure | Definition |
| :--- | :--- |
| `exchange_percent` | 100 × enemy ground strength destroyed in its own turns ÷ ground strength it lost in its own turns; absent when it lost none. |
| `worst_ten_round_own_turn_loss_percent` | The largest share of its ground strength lost in its own turns within any 10 consecutive rounds. |
| `unspent_capacity_percent` | 100 × capacity unspent ÷ capacity available, over its rounds at war while it holds its capital. |
| `supported_attack_percent` | 100 × supported ground attacks ÷ ground attacks, over the rounds in which it owns a tactical bomber that may fly. |
| `units_without_orders_percent` | 100 × units without orders ÷ ground units, over its rounds at war. |
| `victory_hexes_lost_with_idle_unit` | Count of the record's `lost_with_idle_unit` events for the power. |
| `ground_attacks`, `rounds_at_war`, `rounds_with_land_contact`, `first_round_at_war_without_land_contact`, `first_round_with_land_contact_after_that` | Counts and rounds used by the checks of the Standard AI's design. |

The thresholds that turn measures into passed or failed checks are not the gym's: they come from the milestone file.

### 2.4 Milestone File

A TOML file owned by whoever owns the pack's history. For the real pack it is `crates/europe_atlantic_harness/history/milestones.toml`, and its content is set by the Standard AI's design.

| Table | Keys |
| :--- | :--- |
| `[[milestone]]` | `id`, `text` (one sentence for reports), `kind`, and the keys of that kind |
| kind `capitulates` | `nations` (all must fall), `from_round`, `to_round` |
| kind `never_capitulates` | `nation` |
| kind `side_holds` | `side`, `hexes` (all), `at_round` |
| kind `side_never_holds` | `side`, `hexes` (any breaks it) |
| kind `side_regains` | `side`, `hex`, `from_round`, `to_round`: the side holds the hex from some round in the window to the end of the window, after the other side held it |
| kind `score_peaks` | `side`, `from_round`, `to_round`, `at_least_percent_of_start` |
| kind `victor` | `side` |
| `[competence]` | Optional thresholds, one key per check: `min_exchange_percent`, `min_attacks_for_exchange`, `max_ten_round_own_turn_loss_percent`, `max_unspent_capacity_percent`, `min_supported_attack_percent`, `max_units_without_orders_percent`, `max_victory_hexes_lost_with_idle_unit`, `max_rounds_to_land_contact`, `min_rounds_at_war_for_land_contact` |

Hexes are written as `{ x, y }`. A file with an unknown key, an unknown kind, a hex outside the map, a nation the scenario does not have or a window whose end is before its start is refused with a message that names the entry. A game that ended before a milestone's window could be decided leaves that milestone not met, and the note says why.

### 2.5 Seat Protocol (version 1)

One JSON object per line, UTF-8, in each direction. The referee writes to the seat's standard input and reads its standard output. The seat was started with the scenario path and the seed.

| Referee sends | Seat answers |
| :--- | :--- |
| `{"type":"hello","protocol":1}` | `{"type":"ready","protocol":1,"ai_version":<n>,"scenario_bundle_hash":"<hex>","state_hash":"<hex>"}` |
| `{"type":"observe","steps":[<step>...]}` | `{"type":"observed","state_hash":"<hex>"}` |
| `{"type":"play"}` | `{"type":"played","steps":[<step>...],"report":<PowerTurnReport>,"state_hash":"<hex>"}`, or `{"type":"failed","code":"<StandardAiErrorCode>","message":"...","steps":[<step>...]}` |
| `{"type":"stop"}` | Nothing; the seat exits with code 0. |

A `<step>` is `{"kind":"begin_stage2"}`, `{"kind":"finish_stage2"}`, `{"kind":"end_turn"}` or `{"kind":"action","action":<TurnAction>}`, where `<TurnAction>` is the JSON form `sim_core` already gives the type. `<PowerTurnReport>` is the JSON form `standard_ai` gives it, which leaves out the steps.

A seat that cannot apply an observed step answers `{"type":"failed",...}` and exits; the referee records `Diverged` for that seat's side. A line over 64 MiB, a line that is not one JSON object of the expected type, or an unknown `type` is a `Protocol` fault. A seat writes nothing else to standard output.

A `failed` answer to `play` is an `AiError` fault of that seat: the AI must always return a turn. The steps it had applied are not used.

The protocol number changes when a message changes. A referee plays only seats that report its own number.

### 2.6 Building a Seat from a Revision

`ai-gym build --rev <revision>` and every `rev:` entry do the same thing:

1. Resolve the revision to a commit in the repository that holds the gym's own sources. An unknown revision is an error that names it.
2. In the work directory, make a detached working copy of the **baseline commit**: the commit of the gym's own source tree. When that tree has uncommitted changes under `crates/` or the root manifests, the build is refused with a message that says to commit first, because a seat must be reproducible from commits.
3. Replace `crates/standard_ai` in that copy with the directory's content at the entry's commit.
4. Build `ai-gym` there in release mode with the repository's lock file, and keep the program as the entry's seat.

So a seat is the entry's AI on the gym's simulation baseline, and two entries of one run always share the baseline. Work directories are named by both commits; an existing seat for the same pair is reused without a build. A revision whose `crates/standard_ai` does not build on the baseline, or lacks `AI_VERSION`, is reported as not buildable, with the compiler's first error, and takes no part in the run.

The builder runs `git` and `cargo` as subprocesses with an argument list, never through a shell, and passes the revision after resolving it to a commit identifier. It never runs a `git` command that writes outside the work directory's own working copies, and never fetches: bringing a remote branch into the repository is the caller's step.

### 2.7 What the Gym Requires of `standard_ai`

The gym calls `standard_ai::play_power_turn(engine, &TurnOptions)` and reads `AI_VERSION` and `PowerTurnReport`. `docs/openspec/specs/standard_ai/design.md` §2.2.9 promises that these stay stable across versions, that a version is complete under `crates/standard_ai/src`, and that it reads no file or environment at run time. A seat passes `TurnOptions { match_seed, prior_standing_orders: None }`.

### 2.8 Error Taxonomy

`GymError { code: GymErrorCode, message: String }`, with codes `BadArguments`, `ScenarioLoad`, `ExpectationsLoad`, `SeatBuild`, `SeatStart`, `RecordWrite`, `WorkerFailed`. Faults during a game are never a `GymError`: they are outcomes in the record (§2.3.1).

### 2.9 System Invariants

* **INV-1 (CINV-1) — Deterministic records.** A record depends only on the two seats' programs, the scenario, the seed and the options. The gym reads the clock only for the seat time limit and for timings printed to standard error; a time-limit forfeit is marked in the record as not repeatable.
* **INV-2 (CINV-4) — Only legal steps enter a game.** The referee validates every action on its own engine before applying it, and ends turns itself.
* **INV-3 — A seat has no authority.** Nothing a seat sends is trusted: its steps are validated, its hashes compared, its report copied into the record only as counts.
* **INV-4 (CINV-2) — The referee does not help a player.** The referee reads the whole world for the record and sends a seat nothing but steps that were applied to the game. A seat learns of the other side only what its own engine's fog-of-war view shows the AI.
* **INV-5 — One baseline per run.** Every seat of a run reports the same scenario bundle hash, and every process seat built by the gym is built on the gym's baseline commit.
* **INV-6 — No interference.** The gym writes only under its work directory, its record directory and standard streams (G-7).
* **INV-7 — Scope.** The cut adds `crates/ai_gym` and its member lines in the root `Cargo.toml`, and changes no other crate. It is not compiled for `wasm32`.

### 2.10 External Versions

The cut calls no external service. It runs the `git` and `cargo` programs already required to work on the repository, and adds no third-party crate that the workspace does not already pin (`clap`, `serde`, `serde_json`, `toml`, `thiserror`).

### 2.11 Trust Boundaries

* A seat program is code from the repository's own history, run with the user's rights. The gym builds seats only from revisions of the local repository; it does not download code.
* Seat output is untrusted data: bounded line length, strict JSON, every step validated.
* Milestone files and records are local data files, parsed strictly.
* Revision names from the command line are resolved by `git rev-parse` and used afterwards only as commit identifiers.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

* `crates/ai_gym`: library and the `ai-gym` tool.
* Its member lines in the root `Cargo.toml`, and `Cargo.lock`.
* `docs/openspec/specs/ai_gym/handoff_notes.md`: how another machine proposes a candidate, and what the build measured.

### 3.2 Explicit Non-Goals

* **No AI rules.** The gym judges; `standard_ai` decides.
* **No milestones of its own.** The list for the real pack and the thresholds belong to the Standard AI's design and live in the harness.
* **No pictures.** Records can hold map snapshots; drawing them is left to whoever reads the record.
* **No learning.** The gym does not search or tune parameters by itself. It is the measuring instrument for people and agents who do.
* **No human or language-model seat.** Both seats play through `standard_ai`.
* **No network.** Seats are local processes.

### 3.3 Deferred Options

| Option | Why deferred | Revisit when |
| :--- | :--- | :--- |
| Automatic search over tuning values | The first need is to compare hand-written versions. | Versions differ mostly in tuning values. |
| A seat that plays from recorded orders or a language model | Needs an order format beyond `play_power_turn`. | The web client's playtest wants a thinking opponent in the gym. |
| Different versions for different powers of one side | Two seats already answer which version is stronger. | A version is specialised by power. |
| Rating system across many versions | Pairing margins of a handful of versions fit in one table. | More than about ten versions are kept. |
| Using the replay format of `match_protocol` for steps | That cut is not on the integration branch yet. | `match_protocol` is merged; then the step form of §2.5 follows its `ProtocolReplayStep`. |

## 4. Implementation Plan & Verification Strategy

### 4.1 Deliverable Status

| Done | Deliverable | Test Tier |
|---|---|---|
| [ ] | `Seat`, `InProcessSeat`, `ProcessSeat` | unit |
| [ ] | `play_game` | unit, probe |
| [ ] | `GameRecord` | unit |
| [ ] | `score_history` and `load_expectations` | unit |
| [ ] | `measure_competence` and `check_competence` | unit |
| [ ] | `run_tournament` | unit, probe |
| [ ] | `ai-gym play` | unit, probe |
| [ ] | `ai-gym tournament` | unit, probe |
| [ ] | `ai-gym score` | unit |
| [ ] | `ai-gym build` | unit, probe |
| [ ] | `ai-gym seat` | unit |
| [ ] | `GymError` | unit |
| [ ] | `crates/ai_gym/Cargo.toml` and root `Cargo.toml` member lines | linter |
| [ ] | `docs/openspec/specs/ai_gym/handoff_notes.md` | linter |

### 4.2 Invariant & Requirement Coverage Table

| ID | Primary Verification Tier | Grading / Verification Policy |
| :--- | :--- | :--- |
| G-1 | probe | Manual / Live Check |
| G-2 | unit | Deterministic Assertion |
| G-3 | unit | Deterministic Assertion |
| G-4 | unit | Deterministic Assertion |
| G-5 | unit | Deterministic Assertion |
| G-6 | unit | Deterministic Assertion |
| G-7 | unit | Deterministic Assertion |
| G-8 | probe | Manual / Live Check |
| INV-1 | unit | Deterministic Assertion |
| INV-2 | unit | Deterministic Assertion |
| INV-3 | unit | Deterministic Assertion |
| INV-4 | unit | Deterministic Assertion |
| INV-5 | unit | Deterministic Assertion |
| INV-6 | unit | Deterministic Assertion |
| INV-7 | linter | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

* `cargo test -p ai_gym --no-fail-fast` — on small scenarios built for the tests:
  * A game between two in-process seats, and the same game through two process seats of the test build, give equal records (G-3).
  * Faulty seats written for the tests: one that sends a refused action, one that sends an action in the other side's turn, one that ends the turn itself, one that reports a wrong hash, one that writes malformed output, one that never answers, one that exits. Each game ends in a forfeit that names the seat and the fault (G-2, INV-2, INV-3).
  * A seat started on a different scenario is refused before the first turn (INV-5).
  * The referee sends a seat only applied steps (INV-4): a recording seat sees nothing else.
  * Milestone kinds, one table-driven test over met and not-met cases, and refusal of malformed files (G-4).
  * Competence measures on hand-made records with known figures (G-5).
  * A tournament of three entries on two seeds: the number and order of games, margins that sum to zero across a pair, an invalid pairing after a forfeit, and the same table with 1 and with 4 workers (G-6, INV-1).
  * The seat builder on a scratch repository made by the test: it builds an entry, reuses a built seat, refuses a dirty baseline, reports an entry that does not build, and leaves the scratch repository's working tree, index and branches as they were (G-7, INV-6).
  * The tool's arguments, output forms and exit codes.
* `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p ai_gym --all-targets --all-features -- -D warnings`, `cargo test --workspace --no-fail-fast`, `cargo run -p xtask -- check`.
* INV-7: `git diff --name-only` against the cut's base lists only `crates/ai_gym`, the root manifests and the cut's documents; `cargo build --target wasm32-unknown-unknown --workspace` still succeeds with the crate left out of the `wasm32` build.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| Two committed versions play (G-1) | `ai-gym tournament` on the real pack with `rev:` entries for two different commits of the Standard AI's branch and the eight recorded seeds, to the end, with a milestone file. The table is read for sense: margins, wins, milestones, no forfeit. | Agent, command line | Release build; seats under the work directory; records in a scratch directory that is deleted afterward. |
| A candidate from elsewhere | A branch that changes only `crates/standard_ai/src`, made in a separate working copy and fetched, is entered as `rev:` and plays without any change to the main working tree (`git status` before and after). | Agent, command line | A scratch clone stands in for the other machine. |
| Cost (G-8) | Wall time of one real-pack game in process and through process seats, and of the 24-game tournament. | Agent, command line | Local machine with 12 processor threads; figures go to the hand-off notes. |
| The record tells the war | From one record with snapshots, front-line pictures at a few rounds and the control changes of the victory hexes agree with each other and with the milestone report. | Agent, scratch drawing script | Scratch files deleted afterward. |
