---
sdd_cut_archetype: module
sdd_spec_id: SPEC-ai_gym
sdd_level: COMPONENT
sdd_implements: ai_gym
sdd_impl_status: VERIFIED
sdd_depends_on: turn_engine, standard_ai
---

# `ai_gym` — Referee, Seats, History Scoring and Tournaments for AI Versions

## 1. Problem Statement & Goals

### 1.1 Overview

`crates/ai_gym` is the tool that judges versions of the Standard AI. It is native-only tooling for the people and agents who work on the AI; no game client uses it.

In a game in the gym a **referee** holds the one authoritative game and two **seats** each play the power turns of one side for one AI version. The referee keeps a **record** of each game, which the gym scores against a pack's **history milestones** and measures for competence. **Tournaments** compare versions. The crate is a library and a command-line tool, `ai-gym`.

### 1.2 Problem Statement

1. The Standard AI is meant to play a believable, competent war; the cut `ai_play_quality` owns that goal. The AI's own runner plays one version against itself and reports a victor, scores and a few counts. That cannot say whether a rule change made the AI stronger, and it records nothing about where the front was or how armies were spent.
2. The rules of the AI will change many times, one numbered version per commit. Comparing two versions needs both in one game, but two versions of one crate can be linked into a program only by renaming one of them per build, which needs a source rewrite for every revision.
3. A second machine is to propose versions without touching the first machine's working tree. A version therefore has to be something a tool can fetch and build by itself.
4. A comparison is only meaningful when both versions run on the same rule crates and scenario pack. Nothing detects today that they do not. The gym has to catch a difference in the rule crates at the first turn at which it changes a game; it does not have to prove beforehand that there is none.

### 1.3 Measurable Goals

"The real pack" is `scenarios/europe_atlantic`. "Recorded seeds" are the match seeds 1939 to 1946.

| ID | Goal | Measure |
| :--- | :--- | :--- |
| G-1 | Any two versions can play | A game with a process seat for each of two different revisions of `crates/standard_ai` that keep the stable entry point (§2.7) ends with a victor on the real pack. |
| G-2 | The referee decides | Every step that enters the game is validated by the referee's engine before it is applied. After every power turn that the game goes on from, both seats hold the referee's state hash. A seat at fault (§2.2.2) forfeits, and the record names the seat and the fault. |
| G-3 | Repeatable | The same seats, scenario, seed and seating give the same record on every run and for every worker count, timings aside, unless the record is marked `repeatable: false` (§2.3.1). A game between the in-process seat on both sides equals, step for step, the game of the same build played through process seats. |
| G-4 | History score | For a record and a milestone file (§2.4), the gym reports for each milestone whether it was met and in which round, and the number met. Scoring the same record twice gives the same report. |
| G-5 | Competence measures | For each major power of a record the gym reports the measures of §2.3.2 and, when the milestone file holds thresholds, whether each check that applies passed. |
| G-6 | Tournament | For one or more entries and a list of seeds the gym plays the games of §2.2.4 and prints its table; with one entry the table holds self-play only. With a candidate entry it plays only that entry's pairings and self-play. |
| G-7 | No interference | Building a seat from a revision reads the repository and writes only under the gym's work directory. It never changes the caller's working tree, index, branches or stash. Any revision the repository can name, a fetched remote branch included, can be an entry. |
| G-8 | Cost | On the real pack a game through two process seats takes at most three times the wall time of the same game in process. A tournament of two entries on the eight recorded seeds, 32 games (16 between the two entries, 16 in self-play), finishes within 60 minutes on a machine with 12 processor threads, seat builds excluded. That limit assumes a real-pack game of at most 4 minutes in process and does not hold for a slower AI version. A candidate tournament of three entries on the eight recorded seeds, 40 games, finishes within 75 minutes under the same assumption. |

### 1.4 References & Terminology

* **Revision:** anything `git rev-parse` resolves in the repository: a commit, a branch, a remote branch, a tag.
* **AI version:** the rules of the Standard AI at one commit, numbered by `standard_ai::AI_VERSION`.
* **Entry:** one contestant of a game or tournament: a name and a way to get a seat for it (§2.2.5).
* **Seat:** what plays the power turns of one side in one game for one entry.
* **Simulation baseline:** the rule crates and the tooling of the baseline commit, the commit checked out in the repository when a run or build starts (§2.6), and the scenario pack named on the command line. Every seat the gym builds for a run is built on the one baseline.
* **Seating:** which entry plays the Allies and which the Axis.
* **Step:** one `turn_engine::ReplayStep`: open the strategic stage, close it, one action, or end the turn.
* **Pairing margin:** over all complete games (§2.2.4) between entries A and B in a tournament, the sum of (victory points of A's side minus victory points of B's side). Playing both seatings of a seed cancels a side's advantage in the pack.
* **Seed margin:** the part of a pairing margin that comes from one seed, its two seatings summed.
* **Forfeit:** the end of a game by a seat's fault (G-2).
* **At war:** a major power is at war when the engine's rule `sim_core::can_attack_or_raid` holds for it against at least one nation. **A nation at war with the power** is a nation for which it holds. This is the Standard AI's meaning; the `belligerent` flag alone is not used, because it stays set after every enemy has fallen.
* **A side holds a hex** when the hex's controller in the referee's world is a major power of that side. The controller is the major power that controls the nation owning the hex.
* **Side of a hex** (`start_side`, `from_side`, `to_side`): `allies`, `axis`, or `neutral` when the hex has no controller or its controller is on neither playable side.
* **Holds its capital:** `holds_capital` is false only while a major power of the other playable side controls the power's `capital_hex`.
* **Capacity:** the industrial capacity a power may spend in its power turn, the `available_ic` figure of its stockpile. `capacity_available` and `capacity_unspent` are that figure before and after the power's turn (§2.3.1).
* **`CINV-` identifiers:** the core invariants of `docs/openspec/architecture_brief.md`, Section 1.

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
    builder["Seat builder: git archive + cargo"] --> seatbin
```

The referee makes no decision for any power. To fill the record it reads ground truth through `TurnEngine::world()` and `TurnEngine::victory_points()`, which no seat does. A seat is a replica: it keeps its own engine in step by applying every step it is told, and has no authority.

A seat built from a revision is a process of its own, for three reasons: any revision plays without a rename step; a seat that hangs, crashes or exhausts memory cannot take the referee or the other seat with it; and a seat can be a program built elsewhere.

The crate depends on `standard_ai` (for what §2.7 lists only), `turn_engine`, `fog_of_war`, `sim_core` and `scenario_schema`. It does not use `standard_ai::run_match`, so that the AI's own runner and the gym's referee stay independent checks of each other.

### 2.2 Public Interface Contracts

#### 2.2.1 Library: seats and entries

`trait Seat` has four operations:

| Operation | Contract |
| :--- | :--- |
| `describe(&self) -> SeatDescription` | `SeatDescription { entry_name: String, ai_version: u32, scenario_bundle_hash: String, protocol: u32, state_hash: String, baseline_commit: Option<String>, entry_commit: Option<String> }`, where `state_hash` is that of the seat's engine before any step. Read once before the game. |
| `observe(&mut self, steps: &[ReplayStep]) -> Result<String, SeatFault>` | The seat applies steps that others caused, in order, and returns its state hash (lower-case hex). |
| `play_power_turn(&mut self) -> Result<SeatTurn, SeatFault>` | The seat plays the active power's turn on its own engine and returns `SeatTurn { steps: Vec<ReplayStep>, diagnostics: SeatDiagnostics, state_hash: String }`. The steps never include the end of the turn. |
| `stop(&mut self)` | The referee calls it on every started seat when a game ends. A process seat is sent `stop` (§2.5); the in-process seat does nothing. Nothing is answered, and a failure to deliver it changes nothing in the record. |

`SeatDiagnostics { dropped_candidates: Option<u32>, degraded_objectives: Option<u32>, units_without_orders: Option<u32>, land_contact: Option<bool> }` is what the AI reported about its own turn.

`InProcessSeat::new(entry_name, scenario: Arc<StaticScenario>, seed: u64) -> Result<Self, GymError>` is the seat for the gym's own build of the AI. `InProcessSeat::with_player(entry_name, scenario, seed, player) -> Result<Self, GymError>` is the same seat with the turn-playing function given by the caller: `player` is called once per power turn with the restricted engine and returns `AiTurn { steps: Vec<ReplayStep>, diagnostics: SeatDiagnostics }` or a `SeatFault`. `new` passes the adapter of §2.7, and `ai-gym seat` serves an `InProcessSeat` over the protocol of §2.5, so every seat plays its turns through this one routine. Tests pass their own function to show what a seat does with an AI that oversteps.

`ProcessSeat::spawn(entry_name, program: &Path, identity_file: Option<&Path>, scenario_path: &Path, seed: u64, turn_timeout: Duration) -> Result<Self, GymError>` starts `program seat` and speaks the protocol of §2.5. `identity_file` is the one beside a seat built from a revision (§2.6) and gives the description its two commits. For a program entry the gym looks for that file beside the program; when there is one, it passes it and treats the seat as a built seat, the baseline check of §2.2.2 included. The gym's own seat has none, and neither has a program without that file. `spawn` completes the `hello` exchange. `turn_timeout` is the time limit of each exchange (§2.5). Dropping the seat ends the process without waiting on it (§2.5).

**Restricted engine.** Both seat kinds hand `play_power_turn` a restricted engine, not the replica itself. It fixes the permitted side, that of the active power, when the power turn starts. It forwards every call of the engine interface except `end_turn` and a query for any other side, the observer views included. It remembers each refusal, and the seat's turn is then a fault (§2.2.2) however the AI's call ends: `ForbiddenQuery` when a query was refused, otherwise `ForeignStep` for a refused `end_turn`.

`SeatFault { kind: SeatFaultKind, message: String, code: Option<String>, steps: Vec<ReplayStep> }`. The kinds are those of the table in §2.2.2. `code` and `steps` hold what a failed turn reported (§2.5).

**Entries.** `Entry { name: String, source: EntrySource }`, with `EntrySource::{ InProcess, Program(PathBuf), Revision(String) }`. `resolve_baseline(repository: &Path) -> Result<Baseline, GymError>` resolves the commit checked out in the repository and makes the check for uncommitted changes of §2.6. It returns `Baseline { commit: String, clean: bool }` and fails only when the repository has no checked-out commit. A run or a build calls it once. A run records `commit` as its baseline, with `clean` beside it, and compares every seat that has an identity file with that commit, whether or not the baseline is clean. `build_seat(repository: &Path, work_dir: &Path, baseline: &Baseline, revision: &str) -> Result<BuiltSeat, GymError>` builds the seat of a revision on that commit (§2.6), reading nothing from the working tree, refuses a baseline that is not clean, and returns `BuiltSeat { program: PathBuf, identity_file: PathBuf, baseline_commit: String, entry_commit: String, paths_not_applied: Vec<String>, reused: bool }`. A caller who starts a built seat passes `identity_file` to `ProcessSeat::spawn`.

#### 2.2.2 Library: games

`play_game(job: &GameJob, allies: SeatSlot, axis: SeatSlot, options: &GameOptions) -> GameRecord`

| Type | Fields |
| :--- | :--- |
| `GameJob` | `scenario_id: String`, `scenario: Arc<StaticScenario>`, `seed: u64` |
| `SeatSlot` | `Ready(&mut dyn Seat)`, or `NotStarted { entry_name: String, fault: SeatFault }` for a seat that could not be started |
| `GameOptions` | `round_limit: Option<u32>`, `keep_steps: bool`, `snapshot_every: Option<u32>` (rounds between map snapshots), `baseline_commit: Option<String>` (the run's baseline, §2.6), `baseline_clean: Option<bool>` (that baseline's `clean`, §2.2.1; absent when there is no baseline commit), `land_contact_reach: u32` (§2.3.1; default: §2.4), `support_wing_min_ground_attack: u32` (§2.3.1; default: §2.4) |

The referee creates its engine and reads it at once, before it checks the two sides. This read fixes the header's starting holders and starting victory-point totals, and records every nation already capitulated as a capitulation of round 1. A game that already has a victor ends there, as `Victory` with `final_round` 0. An engine that cannot be created is `EngineFailure`.

Before the first turn the referee checks the two sides, the Allied side first. A `NotStarted` slot is the fault `Start`, so with two such slots the Allied side forfeits. Of a started seat the referee checks the description: the gym's protocol number, the scenario's bundle hash, the referee's state hash and, for a seat with an identity file, the run's baseline commit. The message of a `Mismatch` fault names the check that failed and both values, the seat's and the referee's. A side that fails is at fault before any step is played, and its game's record has `final_round` 0 and no round rows.

From the moment the referee's engine reports a victor, the outcome is `Victory`: the referee compares no further hash and makes no further exchange with a seat except `stop`.

The referee's loop, per power turn:

1. **Read before the turn**, ahead of the strategic stage: the active power's available capacity, the ground strength of every major power (kept for the round when this is the round's first power turn), which side holds each victory hex and whose ground units stand on it.
2. Ask the seat of the active power's side to play.
3. Apply the returned steps to the referee's engine one at a time, each action validated first, and measure what each applied action did (§2.3.1). Once the game has a victor, apply no further step of the answer.
4. Compare the seat's hash with the referee's, unless the game already has a victor.
5. **Read after the seat's steps**: the unit, wing and ship counts, the flags, the rear-idle ground units and the other figures of the power's own turn, and the control changes of victory hexes since step 1, the only changes that can be `lost_undefended` events (§2.3.1). When the game already has a victor, also record the capitulations since step 1, take the victory-point totals from the last read of them that succeeded, send both seats `stop` and end the game. The seats are not told the remaining steps.
6. End the turn on the referee's engine.
7. **Read after the turn**, also when `end_turn` ends the game: capitulations since step 1, control changes of victory hexes since step 5, both victory-point totals, the power's unspent capacity and the victor.
8. Tell the playing seat the end-of-turn step, and the other seat all steps of the turn including it; compare both hashes with the referee's. This step is not done when `end_turn` produced the victor: both seats are sent `stop`. A game stopped at the round limit completes it for its last power turn first, and a fault here is a forfeit like any other.

Everything a read finds belongs to the power turn just played and to that turn's round. The game ends with a victor, at the round limit, with a forfeit or with an engine failure. `play_game` never panics; every failure becomes an outcome in the record.

This table is the only list of the faults of a seat. Each one gives the outcome `Forfeit { side, fault }`, with the side of the seat at fault.

| Fault | `SeatFaultKind` |
| :--- | :--- |
| A step the referee's engine refuses | `RefusedStep` |
| A step while the other side is active, an end-of-turn step, or a `failed` answer with the code `ForeignStep` (the AI tried to end the turn, §2.2.1) | `ForeignStep` |
| `end_turn` refused while the game has no victor (the strategic stage left open), a fault of the seat that played the turn | `UnfinishedTurn` |
| A query for the other side (§2.2.1) | `ForbiddenQuery` |
| Any other `failed` answer to `play` | `AiError` |
| The hash after the seat's own turn differs | `HashMismatch` |
| An observed step cannot be applied, or the hash after `observe` differs | `Diverged` |
| A wrong protocol number, scenario hash, starting state hash or baseline commit before the first turn | `Mismatch` |
| A malformed or oversized line (§2.5) | `Protocol` |
| No complete exchange within the time limit | `Timeout` |
| The process ended | `Exited` |
| The seat could not be started, or did not complete the `hello` exchange | `Start` |

#### 2.2.3 Library: scoring

`score_history(record: &GameRecord, expectations: &Expectations) -> HistoryScore`

`measure_competence(record: &GameRecord) -> Vec<PowerCompetence>`

`check_competence(record: &GameRecord, thresholds: &CompetenceThresholds) -> Result<Vec<CompetenceResult>, GymError>` applies the checks of §2.3.2 to the measures of the record. It refuses, with `BadArguments`, a record whose `land_contact_reach` or `support_wing_min_ground_attack` differs from that of the thresholds; the message names the key, the record's value and the file's value. The figures of a record are never reinterpreted.

`load_expectations(path: &Path, scenario: &StaticScenario) -> Result<Expectations, GymError>` reads a milestone file (§2.4).

`load_record(path: &Path) -> Result<GameRecord, GymError>` reads a saved record, parsed strictly.

| Type | Fields |
| :--- | :--- |
| `Expectations` | `milestones` (§2.4), `competence: Option<CompetenceThresholds>` |
| `CompetenceThresholds` | One field for each key of the `[competence]` table (§2.4). Every threshold is optional; `land_contact_reach` and `support_wing_min_ground_attack` have a default: §2.4. |
| `HistoryScore` | `milestones: Vec<MilestoneResult>`, `met: u32`, `total: u32` |
| `MilestoneResult` | `id: String`, `met: bool`, `round: Option<u32>` (the round that decided it, when one did: for a milestone not met, that of the first condition that failed; for one met, the latest of its conditions' rounds), `note: String` (one plain sentence; for a milestone not met it reports the first condition that failed, for example "Poland capitulated in round 9, after the window 2 to 5") |
| `PowerCompetence` | `major_power_id`, and the measures of §2.3.2 |
| `CompetenceResult` | `major_power_id`, `check: String` (a name of §2.3.2), `passed: bool`, `value: Option<i64>`, `limit: Option<i64>`, `applies: bool` |
| `PlayResult` | `record: GameRecord`, `history: Option<HistoryScore>` (present with a milestone file) |
| `ScoreResult` | `file: String`, `allies: String`, `axis: String`, `seed: u64`, `outcome`, `final_round`, both optional final victory-point totals of the record (§2.3.1), `history: HistoryScore`, `measures: Vec<PowerCompetence>`, `checks: Option<Vec<CompetenceResult>>` (absent when the milestone file has no `[competence]` table) |

#### 2.2.4 Library: tournaments

`run_tournament(plan: &TournamentPlan, worker_count: NonZeroUsize) -> Result<TournamentTable, GymError>`

| Type | Fields |
| :--- | :--- |
| `TournamentPlan` | `scenario_path: PathBuf`, `seeds: Vec<u64>`, `entries: Vec<Entry>`, `candidate: Option<String>`, `options: GameOptions`, `expectations: Option<Expectations>`, `turn_timeout: Duration`, `record_dir: Option<PathBuf>`, `repository: PathBuf`, `work_dir: PathBuf` |
| `TournamentTable` | `scenario_id: String`, `scenario_bundle_hash: String`, `baseline_commit: Option<String>`, `baseline_clean: Option<bool>` (absent when the run has no baseline commit), `seeds: Vec<u64>`, `entries: Vec<{ name, source: String, ai_version: Option<u32>, entry_commit: Option<String> }>`, `pairings: Vec<PairingResult>`, `self_play: Vec<SelfPlayResult>`, `games: Vec<GameLine>`, `excluded: Vec<{ entry, reason }>`, `forfeits: Vec<{ entry, kind: SeatFaultKind, code: Option<String>, games: u32 }>`, `unwritten_records: Vec<String>` |
| `PairingResult` | `first: String`, `second: String`, `games: u32`, `pairing_margin: i64` (first minus second), `wins_first: u32`, `wins_second: u32`, `forfeits_first: u32`, `forfeits_second: u32`, `seed_margins: Vec<{ seed: u64, margin: i64 }>` (first minus second), `seeds_won_first: u32`, `seeds_won_second: u32`, `seed_margin_min: Option<i64>`, `seed_margin_max: Option<i64>`, `incomplete: Vec<IncompleteGame>`, `missing: Vec<MissingGame>` (`{ seed: u64, allies: String, axis: String }`; always empty in a table of `run_tournament`), `valid: bool` (true only when `incomplete` and `missing` are both empty) |
| `SelfPlayResult` | `entry: String`, `ai_version: Option<u32>`, `games: u32`, `allied_wins: u32`, `axis_wins: u32`, `milestones_met: Vec<MilestoneTally>` (per milestone, in how many games), `competence_checks: Option<{ applied: u32, passed: u32, not_applicable: u32 }>` (absent when the run has no thresholds), `competence_failures: Vec<CompetenceFailure>` (checks that applied and did not pass), `incomplete: Vec<IncompleteGame>`, `missing: Vec<MissingGame>` |
| `IncompleteGame` | `seed: u64`, `allies: String`, `axis: String`, `outcome` |
| `MilestoneTally` | `id: String`, `text: String`, `games_met: u32` |
| `CompetenceFailure` | `seed: u64`, `major_power_id`, `check: String`, `value: Option<i64>`, `limit: Option<i64>` |
| `GameLine` | `allies: String`, `axis: String`, `seed: u64`, `outcome`, `final_round`, both optional final victory-point totals (§2.3.1), `history: Option<{ met: u32, total: u32 }>` |

For entries E1..En the games are: every unordered pair on every seed in both seatings, and every entry against itself on every seed. With a `candidate`, the name of one entry, the games are only that entry against every other entry on every seed in both seatings, and that entry against itself; the other entries get no self-play and no pairing among themselves. A candidate name that is no entry of the plan is `BadArguments`, and a candidate that cannot be built leaves no game to play. The games run on `worker_count` threads, one game per thread. Pairings are listed in the order of the entries, games by `(allies, axis, seed)`. `forfeits` counts forfeited games by entry, fault kind and code. The table is the same for every worker count (G-3).

A game is **complete** when its outcome is `Victory` or `RoundLimitReached`. In a pairing or a self-play result every count, tally, margin and failed check covers complete games only; the forfeit counts are the exception. A game stopped at the round limit counts with its victory-point totals at the stop, as a win for the side ahead and as a draw when they are level. A game that is not complete is listed under `incomplete` with its outcome. It makes its pairing `valid: false`: the margin is printed but proves nothing, and the table says so. The tool then exits with code 1 (§2.2.5).

A seed with no complete game has no entry in `seed_margins`. A seed is won by the entry its margin favours, and by neither when it is zero.

**A table from saved records.** `table_from_records(scenario, records: &[GameRecord], candidate: Option<&str>, expectations: Option<&Expectations>) -> Result<TournamentTable, GymError>` builds the table that `run_tournament` gives for the same games, without playing: the entries are the entry names in the records, listed in the order of their names, the seeds are the seeds in the records, the games called for are those of a full tournament or, with a `candidate`, those of a candidate tournament, and every pairing, self-play result, milestone count, check and forfeit count follows the rules of this section. An entry's AI version and commit come from the seat descriptions in its records; its source reads `records`, because a record does not hold it. No entry is listed as excluded. A game that the entries and seeds call for and no record holds is a missing game: it is listed with its two entries and its seed, it counts as incomplete, and its pairing or self-play result is not valid. Two records of the same game (the same two entries in the same seating and the same seed) with equal content count once. The call is refused with `BadArguments`, naming the records at fault, when a record is of another scenario, when the records name different baseline commits, when one entry name stands for different entry commits or AI versions, when two records of the same game differ, or when an entry name in a record is not a valid entry name. With thresholds, a record that `check_competence` refuses is refused here in the same way. The table's `baseline_clean` is true only when it is true in every record. A pairing's margin is always the first entry's minus the second's; because a record does not hold the order in which a run listed its entries, a run that listed them in another order than by name shows the same pairing from the other side, and the two tables tell the same result. With a `candidate`, records of games between the other entries are checked like the rest and left out of the table. An entry none of whose seats ever started has no AI version and no commit in the table.

Before the first game `run_tournament` resolves the run's baseline once, with `resolve_baseline(repository)`, puts its commit into `options.baseline_commit` and its `clean` into `options.baseline_clean`, takes `options.land_contact_reach` and `options.support_wing_min_ground_attack` from `expectations` when they hold thresholds, and builds the `Revision` entries under `work_dir`, giving every build that `Baseline`. An entry that cannot be built is left out: the other entries play, and `excluded` names it with the compiler's first error, or with the error that stopped the build before the compiler ran. A baseline that is not clean leaves every `Revision` entry out in this way, and the run keeps its commit. Only when `resolve_baseline` fails does the run have no baseline commit, and each `Revision` entry is left out with that error.

A seat that cannot be started forfeits only its game (§2.2.2), and a worker that panics gives only its game `EngineFailure`. With `record_dir`, each game's record is written there as `<allies>+<axis>+<seed>.json` when the game ends, replacing a file of that name. `+` cannot occur in an entry name (§2.2.5), so two different games of a run never share a file. A record that cannot be written is reported on standard error and listed in `unwritten_records`, and the run goes on. `run_tournament` returns the table in all these cases; it returns a `GymError` only for a failure before any game starts.

#### 2.2.5 Command-line tool `ai-gym`

An **entry** is written `name=source` or just `source`, where `source` is one of: `self` (the in-process seat of the gym's own build), a path to a seat program, or `rev:<revision>` (a seat the gym builds first, §2.6). A program with an identity file beside it is treated as a built seat, baseline check included (§2.2.1). A name matches `[A-Za-z0-9._-]{1,64}` and does not start with a dot; any other name is a `BadArguments` error. Without a name, the name is `self`, `rev-<first 12 characters of the commit>` or the file name of the program, made to fit that pattern; an entry whose revision does not resolve is listed in `excluded` as written. Two entries with the same name are refused, but `--allies` and `--axis` may both give one and the same entry.

| Command | What it does |
| :--- | :--- |
| `ai-gym play --scenario <path> --seeds <list> --allies <entry> --axis <entry>` | Plays one game per seed with that seating and prints the results. When one of its entries cannot be built, it plays nothing and exits with code 1. |
| `ai-gym tournament --scenario <path> --seeds <list> --entry <entry> --entry <entry> ...` | Plays the games of §2.2.4 and prints the table. One entry gives self-play only, and `--candidate` limits play to one entry's games. |
| `ai-gym score --scenario <path> --milestones <file> <record>...` | Scores saved records again, for example after a milestone file changed. A record of another scenario (`scenario_bundle_hash`), or one that §2.2.3 refuses, is refused with a message that names the file. Without a `[competence]` table no check runs and no value is compared. |
| `ai-gym merge --scenario <path> <record or directory>...` | Builds one tournament table from saved records with `table_from_records` (§2.2.4) and prints it, for example from the record directories of several machines that each played some seeds of one tournament. A directory stands for every `.json` file directly in it, and one without such a file is refused. The command drops kept steps and map snapshots from each record as it reads it, because the table needs neither; two records of one game that differ only in those count as equal. It takes `--milestones`, `--candidate` and `--format` as `ai-gym tournament` does, plays nothing and builds nothing. Records that do not belong together are refused as `ai-gym score` refuses a record of another scenario. |
| `ai-gym build --rev <revision>` | Builds the seat program for a revision and prints its path. A build that fails is a `SeatBuild` error. |
| `ai-gym seat --scenario <path> --seed <n>` | Serves one game as a seat over standard input and output (§2.5). Started by the gym, not by people. |

| Flag | Commands | Meaning | Default |
| :--- | :--- | :--- | :--- |
| `--seeds <list>` | play, tournament | Comma-separated seeds and inclusive ranges, as `standard-ai-batch` reads them. | Required |
| `--milestones <file>` | play, tournament, score, merge | Milestone file (§2.4). Adds the history score to each game, and the competence checks to `score` and to the self-play of a tournament or a merged table. For `play` and `tournament` it also sets `land_contact_reach` and `support_wing_min_ground_attack`. | None |
| `--candidate <name>` | tournament, merge | Play only this entry's pairings and self-play (§2.2.4). For `merge`: make the table of this entry's games only. | None |
| `--workers <n>` | play, tournament | Games played at once. | Processor threads |
| `--round-limit <n>` | play, tournament | Stop each game after this round. | None |
| `--turn-timeout-seconds <n>` | play, tournament | Time a process seat has for one exchange (§2.5). | 300 |
| `--record-dir <dir>` | play, tournament | Write each game's record there as `<allies>+<axis>+<seed>.json`. The text output says where the records were written. | None |
| `--snapshot-every <n>` | play, tournament | Put a map snapshot into the record every n rounds. | None |
| `--keep-steps` | play, tournament | Keep every applied step in each game's record. | Off |
| `--format <text\|json\|markdown>` | play, tournament, score, merge | The form of the output, described below. `markdown` is for the versions log. | `text` |
| `--work-dir <dir>` | tournament, play, build | Where seats are built and kept. | `target/ai-gym` under the repository |
| `--repository <dir>` | tournament, play, build | The repository that revisions and the baseline come from. | The one that holds the current directory |

| Command | Exit 0 | Exit 1 | Exit 2 |
| :--- | :--- | :--- | :--- |
| `play`, `tournament` | Every game was complete (§2.2.4), no entry was excluded and every record asked for was written. | Otherwise, a record that could not be written included, because the run did not deliver everything it was asked for; everything that was played is printed. | Bad arguments, an unreadable scenario or milestone file, or a record directory that cannot be created. |
| `score` | The records were scored. | Not used. | Bad arguments, an unreadable file, or a record that does not fit the scenario or the milestone file. |
| `merge` | Every game that the table calls for (§2.2.4) is among the records and complete. | Otherwise: a game is missing or not complete. The table is printed and names each such game. | Bad arguments, an unreadable scenario, milestone file or record, a directory without a record, or records that do not belong together. |
| `build` | The seat was built or reused. | `SeatBuild`. | Bad arguments. |
| `seat` | It ends after `stop`, or when its standard input reaches its end. | It ends after a failure it reported. | Bad arguments or an unreadable scenario. |

With exit code 2 the message says what to correct. Results go to standard output and diagnostics to standard error. `play` and `tournament` also print each game's line to standard error as the game ends. A seat's own standard error is passed through with the entry's name in front of each line.

**Output.** Its reader is the person or agent comparing AI versions. `text` and `markdown` tell the same things, as lines and as Markdown tables. `json` is the library result: `Vec<PlayResult>` for `play`, the `TournamentTable` for `tournament` and for `merge`, and `Vec<ScoreResult>` for `score` (§2.2.3). Every form of a tournament's output starts with the header of the `TournamentTable`: the scenario, the baseline commit, the seeds and the entries.

| About | What `text` and `markdown` tell |
| :--- | :--- |
| A tournament's header | The scenario's identifier and bundle hash, the baseline commit, with "baseline has uncommitted changes" beside it when `baseline_clean` is false (the referee and the `self` seat then come from a tree that the commit does not describe), the seeds, and each entry's name, source, AI version and commit. |
| Each game | Who played which side, the seed, the outcome in words, the round it ended, both victory-point totals where the record has them and the milestones met out of the total. |
| Each forfeited game | The game (allies, axis, seed), the side and entry at fault, the fault kind and code, and the fault's message on one line. A forfeit with `repeatable: false` (§2.3.1) is marked "may not recur". |
| Each pairing | The two names, the pairing margin with its sign explained, "seeds won a–b" each incomplete game and each missing game with both entries and its seed. A pairing that is not valid is marked with the words `proves nothing`; a valid one never carries them. |
| Each entry's self-play | Each milestone's id, text and games met; how many competence checks applied, passed and did not apply, or "no thresholds given: checks not run"; each failed competence check with power, value and limit; each incomplete game; and each missing game. |
| The run | Excluded entries with their reason, forfeits by entry, fault kind and code, and records that could not be written. |

`play` prints a line for each game. `score` prints for each record its game line, each milestone with id, text, whether and in which round it was decided and its note, and each failed check with power, value and limit.

A tournament of entries `v1` and `v2` on two seeds, abridged, in `text`:

```text
Scenario europe_atlantic (bundle 5c0e91…), baseline 3f9a2c1d84b7
Seeds 1939, 1940
Entries
  v1  rev:ai-v1         AI version 1  commit 8b1d40e7a2c5
  v2  rev:origin/ai-v2  AI version 2  commit c64f09b3d1e8
Games
  allies  axis  seed  outcome     round  Allied VP  Axis VP  milestones
  v1      v1    1939  Allies win    104        735      240  8 of 12
  (3 more games)
  v2      v1    1939  Allies win     97        760      210  7 of 12
  (3 more games)
Pairing v1 against v2: margin -310 (v1 minus v2; below zero, v2 did better)
  seeds won 0–2; incomplete games: none
Self-play v1 (AI version 1), 2 games
  H-1  Poland capitulates in rounds 2 to 5   met in 2
  (11 more milestones)
  checks: 41 applied, 40 passed, 29 did not apply
  failed: seed 1940, germany, exchange 61, limit 75
Self-play v2 (AI version 2), 1 game
  (the same form)
  incomplete: seed 1940
Forfeits
  v2 (allies) against v2 (axis), seed 1940: Axis (v2) at fault, Timeout: no complete exchange within 300 s; may not recur
```

### 2.3 The Game Record

#### 2.3.1 Content

| Part | Fields |
| :--- | :--- |
| Header | `scenario_id`, `scenario_bundle_hash`, `seed`, `allies_entry: String`, `axis_entry: String`, `allies: Option<SeatDescription>`, `axis: Option<SeatDescription>` (absent for a seat that did not start), `gym_protocol`, `baseline_commit` (the run's), `baseline_clean: Option<bool>` (absent when the run has no baseline commit), `land_contact_reach`, `support_wing_min_ground_attack`, `nations: Vec<NationId>` (the scenario's nations in identifier order), `victory_hexes: Vec<{ hex, name, victory_points, start_side }>` for every hex with victory points, and both sides' starting victory-point totals (optional). In the record of a game whose engine could not be created, `victory_hexes` is empty and the two totals are absent; in every other record they are present |
| Result | `outcome` (`Victory { side }`, `RoundLimitReached`, `Forfeit { side, fault }`, `EngineFailure { message }`), `repeatable: bool`, `final_round`, and the optional `final_state_hash` and final victory-point totals of both sides |
| Rounds | One row per round: both victory-point totals, and one `PowerRound` for each major power that took a power turn in that round |
| `PowerRound` | `major_power_id`, `at_war: bool`, `land_contact: bool`, `holds_capital: bool`, `ground_units: u32`, `ground_strength: u64` (sum of unit strength in basis points), `air_wings: u32`, `ground_attack_air_wings: u32`, `ships: u32`, `rear_idle_ground_units: u32`, `own_turn_ground_strength_lost: u64`, `own_turn_enemy_ground_strength_destroyed: u64`, `ground_attacks: u32`, `supported_ground_attacks: u32`, `capacity_available: Option<i64>`, `capacity_unspent: Option<i64>` |
| `seat_diagnostics` | `Vec<{ round, major_power_id, diagnostics: SeatDiagnostics }>`: what the seats said about their own turns. No milestone and no check reads it. |
| Events | `capitulations: Vec<{ nation, round }>`, `control_changes: Vec<{ hex, name, round, from_side, to_side }>` for every hex with victory points, and `lost_undefended: Vec<{ hex, round, major_power_id, rear_idle_ground_units }>` |
| Optional | `steps` (with `keep_steps`), `snapshots: Vec<{ round, owners: Vec<i32>, controllers: Vec<Option<MajorPowerId>>, ground_units: Vec<{ hex, nation: i32 }> }>` |

The referee takes these figures from its own world and from the steps it applies:

* **Rounds.** A condition "at round N" reads the game at the end of round N, that is after the `end_turn` of the last power turn of that round. A window "from round A to round B" covers the ends of rounds A to B. In the round in which the game ends, the end of the game is the end of the round.
* **Rows.** A round row holds no `PowerRound` for a power that took no power turn in that round: a capitulated power, or a power whose turn the end of the game cut off. A turn counts as taken once the referee has made the read after the seat's steps (§2.2.2).
* **Counts.** `ground_strength` is the power's strength at the start of the round, kept only in the rows that exist. The unit, wing and ship counts and the flags of a `PowerRound` (at war and holding the capital as §1.4 defines them) are those of the power's own turn.
* **Losses.** The referee compares the strength of every ground unit in its world before and after each applied action of the seat. Decreases, a removed unit counting with its whole strength, are summed for units the active power controls (`own_turn_ground_strength_lost`) and for units of the other playable side (`own_turn_enemy_ground_strength_destroyed`). Increases are ignored, so that reinforcement does not hide losses. Changes inside `end_turn` (supply attrition, events) are not counted.
* **Attacks and wings.** `ground_attacks` is the number of applied `AttackHex` actions of the power turn. `supported_ground_attacks` is the number of those made while an air wing friendly to the attacker could support the attack: the wing held a close-air-support directive whose sector covered the target hex, there was no storm at the target hex or at the wing's airfield, and the wing's nation was active. These are the conditions under which the engine lets the wing support. `ground_attack_air_wings` counts the air wings the power controls whose type has a ground-attack value of at least `support_wing_min_ground_attack`.
* **Rear-idle ground units.** Ground units the power controls that no applied action of this power turn named (an `EntrenchUnit` action does not count as naming its unit; every other applied action does), that stand on no victory hex, and that have no ground unit of the other playable side within 8 hexes. A ground unit carried at sea is never rear-idle; it still counts among the ground units the power controls.
* **Land contact.** The power is at war, and some ground unit it controls stands on a land hex from which a hex owned by a nation at war with the power can be reached over land hexes in at most `land_contact_reach` steps.
* **Values used in play.** `land_contact_reach` and `support_wing_min_ground_attack` are applied while the game is played, and the header holds the two values used (§2.2.3).
* **Capacity.** `capacity_available` is the power's capacity (§1.4) before it spends any in the turn, and `capacity_unspent` is what is left once the engine has paid the production queue at the end of that turn. A power turn that ends the game with no `end_turn` has neither figure.
* **Undefended losses.** A `lost_undefended` event is a victory hex that changed from one playable side to the other during the seat's applied steps, that is a change first seen in the read after the seat's steps (§2.2.2), although no ground unit of the losing side stood on it when that power turn began. A change from or to `neutral` is only a control change. A change first seen in the read after `end_turn` (a capitulation or an event hands the hex over) is recorded as a control change and is never a `lost_undefended` event. `major_power_id` is the major power that controlled the hex's owner, and `rear_idle_ground_units` is that power's figure from its most recent own power turn, 0 before its first.
* **Final values.** For every outcome the final victory-point totals and `final_state_hash` are the last values the referee could read. When a fault cuts a power turn off after some of its steps were applied, those steps show in these final values only: the round rows, the control changes, the capitulations and the snapshots hold what the reads of §2.2.2 counted, so they agree with each other. A game that forfeits before any step (a `Start` or `Mismatch` fault) therefore has as its final values the totals and the state hash read right after the engine was created (§2.2.2). They are absent only when the engine could not be created.
* **Repeatability.** `repeatable` is false when the outcome is a forfeit with fault `Timeout`, `Exited` or `Start`, and true otherwise.
* **Snapshots.** `owners` holds, per hex, an index into the header's `nations`, or -1 for none. The `nation` of a ground unit is an index into the same list.

A figure the engine cannot supply is left out of the record by an amendment of this design, not estimated.

The record is JSON with a fixed field order. It holds no wall-clock time; timings are printed to standard error by the tool. An absent commit is `null` in every JSON form (the fields are `Option<String>`); only the `text` and `markdown` output print the word `unknown`.

#### 2.3.2 Competence measures

Per major power over one record:

| Measure | Definition |
| :--- | :--- |
| `exchange_percent` | 100 × enemy ground strength destroyed in its own turns ÷ ground strength it lost in its own turns; absent when it lost none. |
| `worst_ten_round_own_turn_loss_percent` | For each window of 10 consecutive rounds, the share is 100 × the ground strength lost in its own turns in the window ÷ the ground strength it controlled at the start of the window's first round; the measure is the largest share over all windows. A game of fewer than 10 rounds is one window. A window whose base is zero is skipped, and the measure is absent when all are. |
| `unspent_capacity_percent` | 100 × capacity unspent ÷ capacity available, over its rounds at war while it holds its capital. A power turn without the two figures is left out. |
| `supported_attack_percent` | 100 × supported ground attacks ÷ ground attacks, over the power turns in which `ground_attack_air_wings` is at least 1 and the power made at least one ground attack. Weather that keeps wings on the ground lowers the measure; the threshold in the milestone file allows for it. |
| `rear_idle_ground_percent` | 100 × rear-idle ground units ÷ ground units the power controls, over its rounds at war. |
| `victory_hexes_lost_undefended_with_rear_idle_units` | Count of the record's `lost_undefended` events for the power whose `rear_idle_ground_units` is above zero. |
| `ground_attacks`, `rounds_at_war`, `rounds_with_land_contact`, `first_round_at_war_without_land_contact`, `first_round_with_land_contact_after_that` | Counts and rounds used by the checks of the Standard AI's design. |

Every measure reads only the rows that exist (§2.3.1). A ten-round window whose first round holds no row for the power is skipped, and `rounds_at_war` counts the rows in which the power is at war.

The checks are these; their thresholds come from the milestone file (§2.4).

| Check | Measure | Threshold keys in `[competence]` | Precondition | Passes when |
| :--- | :--- | :--- | :--- | :--- |
| `exchange` | `exchange_percent` | `min_exchange_percent`, `min_attacks_for_exchange` | At least `min_attacks_for_exchange` ground attacks and a non-zero own loss | The measure is at least `min_exchange_percent`. |
| `ten_round_loss` | `worst_ten_round_own_turn_loss_percent` | `max_ten_round_own_turn_loss_percent` | None | The measure is at most the threshold. |
| `unspent_capacity` | `unspent_capacity_percent` | `max_unspent_capacity_percent` | None | The measure is at most the threshold. |
| `supported_attacks` | `supported_attack_percent` | `min_supported_attack_percent` | At least one power turn with a ground-attack air wing and a ground attack | The measure is at least the threshold. |
| `rear_idle_units` | `rear_idle_ground_percent` | `max_rear_idle_ground_percent` | None | The measure is at most the threshold, which the pack sets with room for deliberate garrisons away from victory hexes. |
| `undefended_losses` | `victory_hexes_lost_undefended_with_rear_idle_units` | `max_victory_hexes_lost_undefended_with_rear_idle_units` | None | The measure is at most the threshold. |
| `land_contact` | The rounds from `first_round_at_war_without_land_contact` to `first_round_with_land_contact_after_that` | `max_rounds_to_land_contact`, `min_rounds_at_war_for_land_contact` | At least `min_rounds_at_war_for_land_contact` rounds at war and a first round at war without land contact | Land contact follows within `max_rounds_to_land_contact` rounds. |

A check whose precondition does not hold, one of whose threshold keys is absent from the file, or whose measure is absent has `applies: false` and counts as neither passed nor failed. For `land_contact`, `value` is the number of rounds until contact, and it is absent when contact never followed; that absence does not make the measure absent. A contact that never followed is a failure only when the deadline ran out. When it never followed and the game ended before `max_rounds_to_land_contact` rounds had passed since the first round at war without land contact, the check has `applies: false`.

### 2.4 Milestone File

A TOML file owned by whoever owns the pack's history. For the real pack it is `crates/europe_atlantic_harness/history/milestones.toml`, and its content is set by the design of `ai_play_quality`. This cut delivers a draft of it, which the `ai_play_quality` cut moves to that place (§3.1).

| Table | Keys |
| :--- | :--- |
| `[[milestone]]` | `id`, `text` (one sentence for reports) and `conditions`: a list of one or more condition tables, each with a `kind` and that kind's keys. The milestone is met when every condition is met. |
| kind `capitulates` | `nations` (all must fall), `from_round`, `to_round` |
| kind `never_capitulates` | `nation` |
| kind `side_holds` | `side`, `hexes` (all), `at_round` |
| kind `side_never_holds` | `side`, `hexes` (any breaks it) |
| kind `side_regains` | `side`, `hex`, `from_round`, `to_round`: the side holds the hex from some round in the window to the end of the window, after the other side held it (a game that ends inside the window: below) |
| kind `score_peaks` | `side`, `from_round`, `to_round`, `at_least_percent_of_start` (defined below) |
| kind `victor` | `side` |
| `[competence]` | Optional. The threshold keys are those of the check table of §2.3.2. Also `land_contact_reach` (§2.3.1), 6 by default, and `support_wing_min_ground_attack` (§2.3.1), 1 by default, which a pack sets so that only the wing types meant for ground support count. |

`side` is `"allies"` or `"axis"` in every kind. Hexes are written as `{ x, y }`, and a condition may name only hexes with victory points. Rounds and windows are read as §2.3.1 says. A file with an unknown key, an unknown kind, any other `side`, an empty list of conditions, a hex outside the map or without victory points, a nation the scenario does not have or a window whose end is before its start is refused with a message that names the milestone or key at fault. A game that ended early is judged as "How each outcome is judged" below says.

**`score_peaks`.** Over the ends of all rounds played, take the side's highest victory-point total and the first round that reached it. The condition is met when that round lies in `from_round` to `to_round` and the total is at least `at_least_percent_of_start` percent of the side's starting total; its round is the peak round. A game that ended before `from_round` leaves it not met, and the note says so. A game with a victor, or one stopped at the round limit, that ended inside the window is judged on the rounds played. For a forfeit or an engine failure the table below applies.

**How each outcome is judged.**

| Outcome | How conditions are judged |
| :--- | :--- |
| `Victory` | Every kind is judged on the whole game. |
| `RoundLimitReached` | `capitulates` is judged on the rounds played. `never_capitulates` and `side_never_holds` are judged on the rounds played (`side_never_holds` also reads the starting holders), and their note names the last round played. `victor` is not met, with the note that the game stopped at the round limit without a victor. |
| `Forfeit`, `EngineFailure` | A condition is met only when the rounds played already decide it as met: a capitulation inside its window, a `side_holds` round that was played, a `side_regains` or `score_peaks` window that was played to its end. Otherwise it is not met and the note says why. `never_capitulates`, `side_never_holds` and `victor` are not met, with the note that the game did not finish; one already broken gives its usual note. |

Under every outcome a `side_holds` whose round was not played is not met, and so is a `side_regains` of a game that ended before `from_round`. When a game ends by `Victory` or `RoundLimitReached` inside a `side_regains` window, the condition is judged on the rounds played: it is met when the side holds the hex from some round of the window to the end of the game, after the other side held it. After a forfeit or an engine failure a `side_regains` whose window was not played to its end is not met. For a condition that is not met the note says why.

An invented example of one milestone:

```toml
[[milestone]]
id = "E-1"
text = "The Allies take the city back and their score peaks late in the war"
conditions = [
  { kind = "side_regains", side = "allies", hex = { x = 12, y = 7 }, from_round = 85, to_round = 125 },
  { kind = "score_peaks", side = "allies", from_round = 90, to_round = 150, at_least_percent_of_start = 110 },
]
```

### 2.5 Seat Protocol (version 1)

One JSON object per line, UTF-8, in each direction. The referee writes to the seat's standard input and reads its standard output. The seat was started with the scenario path and the seed.

| Referee sends | Seat answers |
| :--- | :--- |
| `{"type":"hello","protocol":1}` | `{"type":"ready","protocol":1,"ai_version":<n>,"scenario_bundle_hash":"<hex>","state_hash":"<hex>"}` |
| `{"type":"observe","steps":[<step>...]}` | `{"type":"observed","state_hash":"<hex>"}` |
| `{"type":"play"}` | `{"type":"played","steps":[<step>...],"diagnostics":<diagnostics>,"state_hash":"<hex>"}`, or `{"type":"failed","code":"<text>","message":"...","steps":[<step>...]}` |
| `{"type":"stop"}` | Nothing; the seat exits with code 0. |

A `<step>` is `{"kind":"begin_stage2"}`, `{"kind":"finish_stage2"}`, `{"kind":"end_turn"}` or `{"kind":"action","action":<TurnAction>}`, where `<TurnAction>` is the JSON form `sim_core` already gives the type. `<diagnostics>` is an object with the optional fields `dropped_candidates`, `degraded_objectives`, `units_without_orders` and `land_contact`; a missing field is recorded as absent, and an unknown field is ignored. The protocol owns this wire form: it is not the JSON form of a `standard_ai` type.

A seat that cannot apply an observed step answers `{"type":"failed",...}` and exits. A line over 64 MiB, a line that is not one JSON object of the expected type, or an unknown `type` is malformed. A seat writes nothing else to standard output. A seat exits when its standard input reaches its end, so that the seats of an interrupted run end with it. A seat that no longer reads, such as one with a hung AI, can outlive an interrupted run (§3.1).

A `failed` answer to `play` is a fault (§2.2.2), because a seat must always return a turn. Its `code`, `message` and `steps` are kept in the fault in the record, so that the failure can be replayed and read; the steps are not applied to the game. `code` tells an engine fault from an AI fault. It is a short identifier (letters, digits and underscore, at most 64 characters); any other code is recorded as `Other`, and the seat's original text is kept in the fault's message. The code `ForbiddenQuery` is reserved for a turn in which a query was refused (§2.2.1), and the code `ForeignStep` for a turn whose AI tried to end it; the referee records each as the fault kind of that name.

One deadline covers each whole exchange, from the start of writing the request to the end of reading the answer. The referee reads the seat's standard error continuously and kills the process when the deadline passes. After a passed deadline, and when a seat is dropped, it never waits for the seat's streams to close or for its reader threads to end: it ends the process and abandons the readers. On Unix targets the seat is started as the leader of its own process group, and the whole group is ended (§2.10). Elsewhere a child of a killed seat may outlive it (§3.1). §2.2.2 names the fault each of these failures gives.

The protocol number changes when a message changes. A referee plays only seats that report its own number.

### 2.6 Building a Seat from a Revision

`ai-gym build --rev <revision>` and every `rev:` entry build through `build_seat`, which is given the `Baseline`: `ai-gym build` and each run of `play` or `tournament` resolve it once with `resolve_baseline` (§2.2.1). The steps are:

1. Resolve the revision to a commit in the repository (§2.2.5, `--repository`). An unknown revision is an error that names it.
2. With `git archive`, which only reads, export the tree of the **baseline commit** the build is given into that commit's own build directory under the work directory. It is the commit that was checked out in that repository when `resolve_baseline` read it. `resolve_baseline` sets `clean` to false when `crates/` or the root manifests (`Cargo.toml`, `Cargo.lock`, the toolchain file and `.cargo`) have uncommitted changes outside `crates/standard_ai/src`; that check does not refresh the index. When the check itself cannot be made, `clean` is false, the commit is kept, and the reason is printed to standard error. `build_seat` refuses a baseline that is not clean, with a message that says to commit first, because a seat must be reproducible from commits.
3. Replace `crates/standard_ai/src` in the build directory with that of the entry's commit, exported the same way. The crate's manifest and everything else come from the baseline.
4. Build `ai-gym` there with `cargo build --release --locked`, with the target directory set explicitly to that commit's own directory inside the work directory, whatever the environment says. Compiled output is never shared between baseline commits, so a seat can contain only rule crates compiled from its own baseline. Within one baseline, `git archive` gives the exported files their commit's time and Cargo judges freshness by file times, so the builder makes sure that `standard_ai` and everything that depends on it are compiled afresh for every seat build, whatever the file times say.
5. Write an identity file for the program, which lies beside it and carries the program's file name with `.identity.json` appended. It is one JSON object with the keys `baseline_commit`, `entry_commit` and `paths_not_applied`. It holds the baseline commit, the entry commit, and the files in `crates/standard_ai` outside `src` that differ from the baseline. Those files are also printed as a warning, because they are not part of the seat.
6. Move the finished program and its identity file into their place by rename, as the entry's seat.

Builds run one at a time under a lock file in the work directory. A build that finds the lock taken prints one line to standard error that says it is waiting for another build. The lock stays held for as long as a program of the build is still running, also when the gym that started it has been interrupted. Every `git` and `tar` call of the builder has a time limit of two minutes and every `cargo` call one of thirty minutes; a call that passes its limit is ended, and the build fails with `SeatBuild` and a message that names the program and the limit. Each seat's own directory there is named by both commits; an existing seat is reused without a build only when its identity file names the same baseline and entry commits. A revision whose `crates/standard_ai/src` does not build on the baseline, or lacks `AI_VERSION`, cannot be built: `ai-gym build` fails with `SeatBuild`, and `play` and `tournament` treat the entry as §2.2.4 and §2.2.5 say.

The builder runs `git` and `cargo` as subprocesses with an argument list, never through a shell, and passes the revision after resolving it to a commit identifier. It runs no `git` command that writes to the repository, and never fetches: bringing a remote branch into the repository is the caller's step.

### 2.7 What the Gym Requires of `standard_ai`

The gym needs of `standard_ai`:

* `play_power_turn`, `TurnOptions { match_seed, prior_standing_orders }` and `AI_VERSION`;
* read access to `dropped_candidates`, `degraded_objectives`, `units_without_orders` and `land_contact` of `PowerTurnReport`, and to its `steps`;
* for a failed turn, the code, message and applied steps of its error.

A seat passes `prior_standing_orders: None`. One small adapter is the only gym code that reads the report and error items. The adapter is compiled with each seat from the baseline, so these items must not be renamed between versions that are to be compared.

`docs/openspec/specs/standard_ai/design.md` §2.2.9 promises `AI_VERSION`, stable signatures and meaning for `play_power_turn` and `TurnOptions`, that a version is complete under `crates/standard_ai/src`, and that it reads no file or environment at run time. For the gym a version is the content of `crates/standard_ai/src`: a seat takes nothing else from a candidate (§2.6).

Its stable entry point (§2.2.9 there) also covers the items the gym's adapter reads: `steps`, `dropped_candidates`, `degraded_objectives`, `units_without_orders` and `land_contact` of `PowerTurnReport`, and the code, message and applied steps of its error. Each keeps its name, type and meaning; new fields stay free.

The goals and checks of play left the `standard_ai` design for the cut `ai_play_quality` (`docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md` holds them until that cut has a design). This design needs them reworded there:

* Goal G-11 is reworded to need both a positive pairing margin and more seeds won than lost.
* Goal G-12 and check C-4 are reworded to the referee's land contact and rear-idle figures (§2.3).
* Check C-1 is reworded into the gym's two checks: `exchange`, with its precondition of attacks, and `ten_round_loss`, which applies to every power (§2.3.2).
* Check C-3 is reworded to the referee's supported-attack figure: close air support only, over the power turns with at least one air wing counted in `ground_attack_air_wings` and at least one ground attack (§2.3.2).
* Check C-5 is reworded to `victory_hexes_lost_undefended_with_rear_idle_units`.

What the `ai_play_quality` cut adds for the gym is in §3.1.

### 2.8 Error Taxonomy

`GymError { code: GymErrorCode, message: String }`. Faults during a game are never a `GymError`: they are outcomes in the record (§2.3.1).

| `GymErrorCode` | Raised when | Exit code of `ai-gym` |
| :--- | :--- | :-: |
| `BadArguments` | An argument or entry name is not accepted, or a record does not fit the scenario or milestone file it is scored against. | 2 |
| `ScenarioLoad` | The scenario cannot be loaded. | 2 |
| `ExpectationsLoad` | The milestone file cannot be read or is refused. | 2 |
| `RecordLoad` | A record cannot be read. | 2 |
| `SeatBuild` | A seat cannot be built: an unknown revision, uncommitted changes or a compile error. `play` and `tournament` leave the entry out. | 1 |
| `SeatStart` | A seat cannot be started. In `play` and `tournament` the game is a forfeit. | 1 |
| `RecordWrite` | The record directory cannot be created before the first game. | 2 |

### 2.9 System Invariants

* **INV-1 (CINV-1) — Deterministic records.** A record depends only on the two seats' programs, the scenario, the seed and the options. The gym reads the clock only for the seat time limit, for the time limits of the programs the seat builder runs (§2.6) and for timings printed to standard error. A forfeit that need not happen again on another run is marked `repeatable: false` (§2.3.1).
* **INV-2 (CINV-4) — Only legal steps enter a game.** The referee validates every action on its own engine before applying it, and ends turns itself.
* **INV-3 — A seat has no authority.** Nothing a seat sends is trusted: its steps are validated and its hashes compared, and what it says about its own turn is kept apart as `seat_diagnostics`. No milestone and no competence check reads a figure supplied by a seat; every figure they read is defined in this design from what the referee sees.
* **INV-4 (CINV-2) — The referee does not help a player.** The referee reads the whole world for the record and sends a seat nothing but steps that were applied to the game. The AI in a seat can read only the view of the side it plays (§2.2.1).
* **INV-5 — One baseline per run.** Every seat of a run reports the same scenario bundle hash, and a seat with an identity file that names a baseline commit other than the run's is refused before the first turn. A run has a baseline commit whenever the repository has one (§2.2.1). A program without an identity file is held only by the scenario hash and the state hashes. A seat the gym builds differs from the baseline only in the content of `crates/standard_ai/src`. Any other rule difference ends the game as invalid at the first state hash that the referee compares and finds different (§2.2.2); that there is none is not proven beforehand.
* **INV-6 — No interference.** The gym writes only under its work directory, its record directory and standard streams, and building a seat runs no `git` command that writes to the repository (G-7).
* **INV-7 — Scope.** The cut changes only the paths of §3.1, and `standard_ai` does not depend on `ai_gym`. The whole content of the crate and its binary is compiled only for targets other than `wasm32`, so on `wasm32` the crate is empty and every existing workspace command for that target keeps working unchanged.
* **INV-8 — The record suffices.** The record holds every capitulation and every control change of a victory hex, each in the round in which it happened. For a complete game (§2.2.4) it holds the final victory-point totals (after a victory inside a seat's steps, the last that could be read, §2.2.2). Every milestone kind can be decided from the record alone.
* **INV-9 — A run ends with its table.** No process seat can make a game wait longer than the time limit per exchange; the in-process seat runs inside the referee and has no time limit. The programs that the seat builder runs have time limits of their own (§2.6). A tournament that has started a game returns the table of the games that were played. This invariant speaks of runs that are not interrupted from outside.

### 2.10 External Versions

The cut calls no external service. It runs the `git` and `cargo` programs already required to work on the repository. The seat builder unpacks the export of `git archive` with the system `tar` program. It gives `git` the place of the archive as an ordinary absolute path, never in the `\\?\` form of Windows, and runs `tar` in the directory of the archive with names that have no directory part, so that both the BSD and the GNU `tar` found on Windows take them. On Unix targets it ends a seat's process group (§2.5) with the system `kill` program, so no crate is added for that. It adds no third-party crate that the workspace does not already pin (`clap`, `serde`, `serde_json`, `toml`, `thiserror`).

### 2.11 Trust Boundaries

* Building and playing an entry runs its code with the user's rights, so naming a revision or a program as an entry is the user's approval to run it. The gym does not sandbox seats: a branch from an untrusted source must be read before it is entered.
* Seat output is untrusted data.

## 3. Scope Boundaries, Non-Goals & Deferred Options

### 3.1 In Scope

These are the only paths the cut changes:

* `crates/ai_gym`: library and the `ai-gym` tool.
* Its member lines in the root `Cargo.toml`, and `Cargo.lock`.
* The cut's documents: `docs/openspec/specs/ai_gym/`, the decision ledger `docs/openspec/decisions-machine2-ai_gym.md`, and the cut's registration and notes in `docs/openspec/architecture_brief.md`.
* Among those documents, `docs/openspec/specs/ai_gym/milestones_draft.toml` holds the milestones H-1 to H-12 in the format of §2.4, without a `[competence]` table. The `ai_play_quality` cut moves it to its place in the harness (§2.4) and owns it from then on.
* Among those documents, `docs/openspec/specs/ai_gym/handoff_notes.md` says how another machine proposes a candidate, what the build measured and what was unclear in the output (§4.3.3). It names two limits of §2.5: on targets other than Unix a child of a killed seat may outlive it, and a seat that no longer reads can outlive an interrupted run. It also reports two changes that the `turn_engine` design needs: that design must name `ai_gym` as a match host (its referee and seats create engines, and the referee reads `victory_points()`), and it must name the gym's referee as a native-only reader of `TurnEngine::world()`. That design belongs to another machine, so this cut reports the needs and does not edit it.

This cut changes nothing in `crates/europe_atlantic_harness`. The `ai_play_quality` cut adds the gym there as a development dependency for native targets only, together with the milestone file, moved from the draft above, and the history test. `standard_ai` never depends on `ai_gym`. The gym in turn uses nothing of `standard_ai` beyond the items of §2.7, because it is also compiled against older revisions of that crate; for that reason it reads seed lists and scenario paths with code of its own that follows the rules of the Standard AI's tool. Order of work: the gym is built on AI version 1, the `standard_ai` cut is finalized after it, and `ai_play_quality` follows both.

### 3.2 Explicit Non-Goals

* **No AI rules.** The gym judges; `standard_ai` decides.
* **No milestones or thresholds of its own.** They belong to the pack's owner (§2.4). The draft of §3.1 only writes the Standard AI's milestones in the file format.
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
| [x] | `Seat`, `InProcessSeat`, `ProcessSeat` | unit |
| [x] | `play_game` | unit, probe |
| [x] | `GameRecord` | unit |
| [x] | `score_history` and `load_expectations` | unit |
| [x] | `load_record` | unit |
| [x] | `measure_competence` and `check_competence` | unit |
| [x] | `run_tournament` | unit, probe |
| [x] | `table_from_records` | unit |
| [x] | `build_seat` | unit |
| [x] | `resolve_baseline` | unit |
| [x] | `ai-gym play` | unit, probe |
| [x] | `ai-gym tournament` | unit, probe |
| [x] | `ai-gym score` | unit, probe |
| [x] | `ai-gym merge` | unit, probe |
| [x] | `ai-gym build` | unit, probe |
| [x] | `ai-gym seat` | unit |
| [x] | `GymError` | unit |
| [x] | `crates/ai_gym/Cargo.toml` and root `Cargo.toml` member lines | linter |
| [x] | `docs/openspec/specs/ai_gym/milestones_draft.toml` | unit |
| [x] | `docs/openspec/specs/ai_gym/handoff_notes.md` | linter |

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
| INV-8 | unit | Deterministic Assertion |
| INV-9 | unit | Deterministic Assertion |

### 4.3 Verification Plan & Evaluation Harness Architecture

#### 4.3.1 Offline Verification Plan

* `cargo test -p ai_gym --no-fail-fast` — on small scenarios built for the tests, unless a bullet names the real pack:
  * A game between two in-process seats, and the same game through two process seats of the test build, give equal records (G-3).
  * Faulty seats written for the tests: one that sends a refused action, one that sends an action in the other side's turn, one that ends the turn itself, one that reports a wrong hash, one that writes malformed output, one that never answers, one that exits, and one whose test AI asks for the other side's view. Each game ends in a forfeit that names the seat and the fault (G-2, INV-2, INV-3, INV-4).
  * A seat that exits as soon as the deciding step has been applied: the game is still a victory (G-2).
  * A seat program whose child process holds the pipes open and never answers: the game ends as `Timeout` within the time limit plus a small margin (INV-9).
  * A seat started on a different scenario, and a built seat whose identity file names another baseline commit, are refused before the first turn (INV-5).
  * The referee sends a seat only applied steps (INV-4): a recording seat sees nothing else.
  * A capitulation decided in `end_turn` is recorded in its own round, and a game that `end_turn` ends has its final totals and last capitulation in the record (INV-8).
  * A power that queues production for its whole capacity shows no unspent capacity.
  * A victory hex falls empty while a known unit of its owner sits idle in the rear, entrenching in the turn that is read, and counts in `victory_hexes_lost_undefended_with_rear_idle_units`; one that falls although it had a defender does not, neither does an empty one that a capitulation hands over, and neither does a neutral's victory hex that joins a side during a seat's steps.
  * Milestone kinds, one table-driven test over met and not-met cases, and refusal of malformed files (G-4).
  * The milestone draft of §3.1 loads against the real pack with H-1 to H-12, which shows that the format of §2.4 can express them (G-4).
  * Competence measures on hand-made records with known figures (G-5).
  * A tournament of three entries on two seeds: the number and order of games, an invalid pairing after a forfeit, and the same table with 1 and with 4 workers; the same tournament with its entries listed in the reverse order gives every pairing the same games and the negated margin (G-6, INV-1). With a candidate, only the candidate's games are played, and their number is checked.
  * The seat builder on a scratch repository made by the test: it builds an entry, reuses a built seat, refuses a baseline that `resolve_baseline` reports as not clean (with its commit still named), and reports an entry that does not build. It builds an older entry after a newer one, and the two seats report different `AI_VERSION` numbers. A commit made between two builds that are given the same baseline leaves both seats on that first baseline. After a build the scratch repository's `.git` directory lists no new worktree, ref or stash, and its index and working tree are unchanged (G-7, INV-6).
  * The tool's arguments, output forms and exit codes.
* `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo clippy -p ai_gym --all-targets --all-features -- -D warnings`, `cargo test --workspace --no-fail-fast`, `cargo run -p xtask -- check`.
* INV-7: `git diff --name-only` against the cut's base lists only paths of §3.1; `cargo build --target wasm32-unknown-unknown -p ai_gym` succeeds and produces an empty library.

#### 4.3.2 Behavioral Evaluation Harness Architecture

Eval Scope: None (Purely Deterministic Cut — No Runtime LLM/Agent Behavior)

#### 4.3.3 Practical & Real-Environment Testing Strategy

The live checks that need a milestone file use the draft of §3.1.

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| Two committed versions play (G-1) | `ai-gym tournament` on the real pack with `rev:` entries for two different commits of the Standard AI's branch and the eight recorded seeds, to the end, with a milestone file. The table is read for sense: margins, wins, milestones, no forfeit. | Agent, command line | Release build; seats under the work directory; records in a scratch directory that is deleted afterward. |
| A candidate from elsewhere | A branch that changes only `crates/standard_ai/src`, made in a separate working copy and fetched, is entered as `rev:` and plays without any change to the main working tree (`git status` before and after). | Agent, command line | A scratch clone stands in for the other machine. |
| Cost (G-8) | Wall time of one real-pack game in process and through process seats, of the 32-game tournament and of the 40-game candidate tournament. | Agent, command line | Local machine with 12 processor threads; figures go to the hand-off notes. |
| The record tells the war | From one record with snapshots, front-line pictures at a few rounds and the control changes of the victory hexes agree with each other and with the milestone report. | Agent, scratch drawing script | Scratch files deleted afterward. |
| The output can be read | The Markdown form of a tournament, one `ai-gym score` output, and the output of a run with one entry that does not build and one game that forfeits (a short time limit) are read. What was unclear goes into the hand-off notes. | Agent, command line | Release build; records in a scratch directory that is deleted afterward. |
| Records of several runs merge | Two runs of one tournament on the real pack, each with half of the seeds, are merged with `ai-gym merge`; the table equals the table of one run over all the seeds, apart from the entries' sources. | Agent, command line | Release build; a short round limit is enough; records in a scratch directory that is deleted afterward. |
