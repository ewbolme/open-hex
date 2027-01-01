# `ai_play_quality`: material moved out of the `standard_ai` design

This file is input for the design of the cut `ai_play_quality`. It is not a design and nothing is built from it. On 2027-01-01 the project's owner agreed to split the Standard AI work in two: `standard_ai` delivers an AI that functions (legal, finished, deterministic games), and `ai_play_quality` makes it an opponent worth playing. Everything below stood in `docs/openspec/specs/standard_ai/design.md` until that day and is quoted unchanged, with the section numbers it had there. The design of this cut decides what to keep.

## 1. Purpose as it stood

**Purpose.** The Standard AI exists so that a person has an opponent worth playing on the real pack, and so that a game between two Standard AIs reads as an approximate replay of the Second World War in Europe. Believable, competent play (G-9 to G-12) is the first goal of this cut and outranks every other goal: a version that plays legal, fast, deterministic turns and a bad war has failed. The rules by which the AI plays are therefore expected to change many times, one numbered AI version per commit. Each version is judged by the gym, which is a cut of its own (`ai_gym`, `docs/openspec/specs/ai_gym/design.md`): it lets one version play another on the same simulation, scores games against history milestones and runs tournaments. §2.2.9 says what this crate owes the gym.

## 2. Goals

| ID | Goal | Measure |
| :--- | :--- | :--- |
| G-9 | A believable war | The release version, playing every power of both sides on the real pack, meets each history milestone of the real pack (§2.2.7) in at least 6 of the 8 recorded-seed games, as scored by the gym. |
| G-10 | Competent play | In each recorded-seed game of the release version, every major power passes the competence checks of §2.3.3 (it does not throw its army away, it replaces losses, it spends its capacity, its attacks have support where support exists). |
| G-11 | Each version is stronger | In a gym tournament on the real pack the release version has a positive pairing margin against every earlier version that is still kept (§2.2.9). |
| G-12 | Armies cross the sea | In at least 6 of the 8 recorded-seed games, every major power that is at war for 30 rounds or more has land contact (§1.4) within 30 rounds of the first round in which it is at war with no land contact. |

**Order of the goals.** G-9 to G-12 are the purpose of the cut. G-1 to G-8 are conditions that every version must keep while it pursues them. History is steered by the scenario and strength by the AI: when a stronger AI makes the war less historical, the pack is adjusted (§3.1) and the AI is not weakened.

**No silent narrowing.** A goal from G-9 to G-12 that the release version does not meet is reported to the project's owner with its figures and stays in this table as written. The build does not reword such a goal, exempt a power from it, or move a milestone's window on its own decision.

Goal G-4 of `standard_ai` also said: "Poland capitulates by round 26". Version 1 does not meet it (on match seed 1939 Poland never capitulates), so the clause left G-4 and is covered here by milestone H-1, which is stricter.

## 3. Terms

* **History milestone:** a dated expectation about a game on a pack, for example that a nation capitulates within a window of rounds (§2.2.7).
* **Pairing margin:** over all games of two versions A and B in a tournament, the sum of (victory points of A's side minus victory points of B's side), with every seed played twice so that each version plays each side.
* **Release version:** the AI version at the commit that finalizes this cut.

## 4. History milestones of the real pack (was §2.2.7)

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

## 5. Log of versions and candidates (was §2.2.9)

* **A log of versions.** `docs/openspec/specs/standard_ai/versions.md` gets one entry per version: what changed in the doctrine, the simulation baseline it was judged on, its history milestones met out of 8 games, its pairing margin against the previous version, and its cost figures. `doctrine.md` beside it always describes the current version in full.

**Candidates.** Anyone may propose a version as a branch that changes only files under `crates/standard_ai/src` and the two documents above, leaves the signatures of §2.2 and every invariant of §2.6 intact, and passes `cargo test -p standard_ai`. The gym judges a candidate exactly as it judges a version of this branch. A candidate becomes the next version when it meets G-11 against the current version and does not meet fewer history milestones; the owner of this cut merges it and gives it the next number.

## 6. Competence checks (was §2.3.3)

G-10 is measured per major power and per game from the referee record of the gym, which sees the whole game. The thresholds are tuning values: they start from these figures and the versions log records every change with its reason.

| ID | Check | Measure |
| :--- | :--- | :--- |
| C-1 | It does not throw its army away | For a power that makes 20 ground attacks or more: over the game, the enemy ground strength destroyed in its own turns is at least 75% of the ground strength it loses in its own turns; and in no 10 consecutive rounds does it lose more than 40% of its ground strength in its own turns. |
| C-2 | It spends what it has | Over the power's rounds at war while it holds its capital, at most 20% of its available industrial capacity is left unspent. |
| C-3 | Its attacks have support | For a power that owns a tactical bomber wing: at least 25% of its ground attacks are made with close air support, counted over the rounds in which one of its bombers may fly. |
| C-4 | Its army has orders | Over the power's rounds at war, at most 5% of its ground units are left without orders (§2.2.4, `units_without_orders`). |
| C-5 | It holds what matters | The power loses none of its own victory hexes to an enemy while a ground unit of its own stands unused (without orders, or holding a hex with no enemy within 8 hexes) within 4 hexes of that victory hex. |

Version 1 fails C-1 (Germany) and is the reference for what these checks must catch.

## 7. Scope (was §3.1)

* `AI_VERSION`, `docs/openspec/specs/standard_ai/doctrine.md` and `docs/openspec/specs/standard_ai/versions.md` (§2.2.9).
* The history milestones of the real pack and the release-build test that scores them (§2.2.7).
* **Movement of armies by sea**, both to a friendly coast and as an opposed landing (§2.3.2). The first design deferred it and so left the USA and the United Kingdom unable to reach the continent.
* **Changes to the pack `scenarios/europe_atlantic` that believable play needs:** corrections to the start position and to numbers that make the historical course impossible under competent play, and history aids in the form the scenario schema already allows (dated or conditional events that add forces, change morale or supply, or grant bonuses, such as reserves that appear near threatened cities). The scenario design's statement that balance is not a goal is withdrawn by an amendment to `docs/openspec/specs/europe_atlantic_scenario/design.md` in this cut. Each change names the milestone or check it serves and is judged by the gym on the eight recorded seeds before and after.
* **Corrections of simulation faults.** When a game shows a rule crate doing something its own design does not say, or something no player could accept, the fault is corrected before any further AI version is judged, because every comparison of versions rests on the simulation. A fault in a crate of this machine's cuts (`naval_and_air_ops`, the pack, the harness) or in an earlier rule crate is corrected here with a test in the owning crate; a fault in a crate another machine is working on (`campaign_and_events`, `turn_engine`, `match_protocol`) is reported to its owner with the evidence and is not changed here. A change that adds a rule, rather than correcting one, is a feature and goes through its own design.

## 8. Verification (was §4.3.1 and §4.3.3)

A second release-build test in the harness: has the gym's library play the eight recorded-seed games with the current version on every seat and score them: each history milestone of §2.2.7 met in at least 6 games (G-9), every competence check of §2.3.3 passed by every major power in every game (G-10), and the land-contact rule of G-12. Its budget is 30 minutes on the build machine, and a run over budget is handled like a G-7 miss (§1.3).

| Outcome | What must be demonstrated | Executor | Environment and limits |
| :--- | :--- | :--- | :--- |
| The game reads as a war | For each AI version: front-line pictures of one recorded-seed game at the dates of the milestones, drawn from the gym's referee record, and a short account of the campaign that names anything implausible. Each implausible thing is traced to the AI's rules, the pack or a rule crate and handled under §3.1. | Agent, reading gym output and pictures | Pictures and scratch output are deleted after the entry in `versions.md` is written. |
| Each version is stronger (G-11) | A gym tournament on the real pack between the new version, its predecessor and version 1: eight recorded seeds, both seatings. The table of pairing margins and history milestones goes into `versions.md`. | Agent, command line | Local machine; seats built by the gym from committed revisions only. |
| A thinking opponent | After the release version is fixed, a few rounds of the real pack are played against a side whose orders are written by a language model through the orchestrator's mock provider, to see how the AI answers moves it would not make itself. This belongs to the `web_client` playtest and is recorded here as its input. | Agent | Mock provider only; no paid call. |

## 9. Rewordings the gym's design asks for

`docs/openspec/specs/ai_gym/design.md` §2.7 asks that the goals and checks above be reworded to the figures the gym measures:

* G-11 needs both a positive pairing margin and more seeds won than lost.
* G-12 and check C-4 use the referee's land contact and rear-idle figures.
* Check C-1 becomes the gym's two checks, `exchange` and `ten_round_loss`.
* Check C-3 uses the referee's supported-attack figure.
* Check C-5 uses `victory_hexes_lost_undefended_with_rear_idle_units`.
* The milestone file moves from `docs/openspec/specs/ai_gym/milestones_draft.toml` to `crates/europe_atlantic_harness/history/milestones.toml` and gains its `[competence]` thresholds.

## 10. What exists when this cut starts

* AI version 1 on `cut-13-standard-ai`, with the account of one full game and its faults of play in `docs/openspec/specs/standard_ai/handoff_notes.md`.
* The tests of `crates/standard_ai` pin the rules of version 1 (§2.3 of that design). A version that changes a rule has to rework the tests that pin it through the test author; a trial of the first rule changes broke 19 of them.
* One test left the harness with the split: `poland_capitulates_early` in `crates/europe_atlantic_harness/tests/ai_full_game.rs`. Milestone H-1 replaces it.
* The results of the once-over of version 1 are in `docs/openspec/decisions-machine2-standard_ai.md` (DEC-M2-121, DEC-M2-128, DEC-M2-130), including two rules that were tried and rejected.
* The owner wants a proposed version to be a folder of AI source that the gym can build, not a git branch per proposal. The gym has no such entry kind yet.
* Known faults of the simulation and of the pack that play has shown, and that were not corrected, are listed in the hand-off notes of `standard_ai` and of `europe_atlantic_scenario`.
* Machine 1's review of `standard_ai` (`docs/openspec/peer-notes/m1-review-of-standard_ai.md`, 2027-01-01) left three things to this cut:
  * **The AI reads the whole map twice in each power turn.** The strategic stage builds the full situation (enemy presence, land regions, routes, postures, garrisons, convoy routes) and uses only the war status, the hex map, the spotted enemy units and each theatre's forces; the turn player then builds it again for the theatres. A lighter reading for the strategic stage would shorten every turn without changing a decision or a recorded hash. How much time it saves has not been measured.
  * **Four nations cannot capitulate.** No combination of the pack's events brings the morale of the United Kingdom (8000, threshold 2500), the Soviet Union (7500, threshold 2000), the United States (8000, threshold 1000) or Finland (9000, threshold 5000) to its threshold. So the Axis can win on victory points only, never by capitulation, and Finland never falls. The correction of capitulation in `europe_atlantic_scenario` §2.3.6 covered six other nations. Whether this is wanted is a question for the owner; a war in which Britain and the Soviet Union cannot be beaten may not be the game he wants.
  * **New units all go to one theatre.** The AI picks one theatre for each force class before it fills the queue and does not count what it queues, so a theatre just below 128 units of a class gets every new unit of the turn. A theatre's plan holds at most 128 objectives, so the units beyond that get no orders.
