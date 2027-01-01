# Hand-off notes: `standard_ai`

These notes are for the cuts that use the Standard AI after this cut (`wasm_bridge`, `web_client`,
`ai_play_quality`), for the owners of two other crates, and for whoever reports on the product.

## What this cut delivers, and what it does not

The cut delivers an AI that **works**: it plays legal turns for every major power from the view its
side may see, games end, a game repeats exactly from its seed, and a turn is cheap enough for a
browser. It is AI version 1.

It does **not** deliver an opponent worth playing. In the game described below France takes Munich
in round 8, Germany never takes Warsaw, the USA never enters the war and no army moves by sea. Every
report on the product must say so until the cut `ai_play_quality` has changed it. That cut starts
from the last two sections of these notes and from
`docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md`.

## For `wasm_bridge`

The design's §2.2.8 describes the wiring. The points below are the ones a bridge can get wrong.

1. **Two ways in.** `play_power_turn` is for a caller that owns the whole turn, such as a computer
   opponent in the browser. The orchestrator's fallback seam owns stage entry, the action log and
   `end_turn` itself, so it uses the planners: `plan_strategic_turn`, `plan_theater_directives` and
   `plan_theater`.
2. **Garrison actions.** `plan_theater` returns `TheaterOrders`: a plan and `garrison_actions`. The
   present seam passes on only the plan. Until the bridge validates and applies the garrison
   actions before the theatre's executor call, garrisons under the seam are not entrenched.
3. **One directive result per turn.** Derive every theatre call of a turn from one
   `plan_theater_directives` result and the view it read. The rule that a duty has one owner holds
   only within one such result.
4. **Pass directives unchanged.** Give `plan_theater` each directive exactly as
   `plan_theater_directives` returned it. What a hand-made directive does is not specified, apart
   from `UnknownTheater` for a theatre the power does not have.
5. **The view after a partly committed Stage 2.** Pass the current Stage 2 validation view. From a
   view frozen at turn start the planner cannot see what was already spent or queued. Even the
   current view does not tell what was spent earlier in the turn, so the budget rules apply to what
   is left: the 40% share and the research share are shares of the remaining capacity, and the
   planner can add a second research investment to one that an earlier stage already made (the
   engine allows several in a turn). Only the balance of force classes counts what is already in
   the queue. The engine's validation keeps the turn legal in every case.
6. **A planner error must not fail the policy.** A planner can return an error, and a second call
   on the same input returns the same error. When `plan_strategic_turn` fails, add no actions. When
   `plan_theater_directives` fails, use the standing orders of the orchestrator's trivial policy.
   When `plan_theater` fails or returns no plan, let the executor hold that theatre.
7. **Who may see what.** `PowerTurnReport`, `StrategicTurnPlan`, `TheaterDirectivePlan`,
   `TheaterOrders`, `StandingOrderSummary` and `StandardAiError` hold what the acting side sees and
   intends. In a live match, show them only to that side. `MatchSummary` covers both sides and is
   for games in which the AI plays every power.
8. **After an error of `play_power_turn`** other than `MatchEnded`: keep `steps_applied`, call
   `end_turn` once, and do not call `play_power_turn` again in that turn. If the engine refuses
   `end_turn`, restore the last checkpoint or replay the step log.
9. **Small things.** The seed crosses the boundary as `MatchSeedHex`. A prior standing-order
   summary that cannot be decoded is passed as none. To keep High Command orders for their 3-round
   window, pass the High Command summary again each turn.
10. **Changes to the types.** A new field on a serialized type of this crate changes the type the
    bridge exports, so it needs a design amendment together with `wasm_bridge`.
11. **After a turn that ended the match.** When `PowerTurnReport::match_ended` is true, do not end
    the turn. With the session of `match_protocol`, seal the last turn with
    `MatchSession::seal_terminal_turn` instead of `MatchSession::end_turn`. This comes from Machine
    1's review, which checked the two crates against each other by reading; no test plays a game
    through both yet.

**Checked against the TypeScript side.** A scratch Node program passed the standing-order summaries
of 36 power turns on the real pack (seed 1939, rounds 1 to 6) through
`validateStandingDirectivesSnapshotStructure` of `packages/agent-prompts-and-memory`. All were
accepted, and `applyStrategicMemoryUpdate` stored them unchanged. A summary without
`fallback_reason` was rejected, as it should be. This check was run by a worker agent in a scratch
directory; the program is not in the repository.

## For `wasm_bridge` and `web_client`

`play_power_turn` is one synchronous call that is never cut short. In a browser it belongs in a
worker, not on the thread that draws. Measured on `wasm32` under Node (release build, no
`wasm-opt`), whole game of seed 1939, 590 power turns:

| Figure | Value | Goal G-7 |
| :--- | :--- | :--- |
| Median power turn | 0.23 s | at most 2 s |
| 90th percentile | 0.60 s | |
| Worst power turn (USSR, round 56) | 1.16 s | at most 10 s |
| Creating the game (unpack, build scenario, create engine) | 0.22 to 0.28 s | |
| Memory of the Node process, peak | 115 MiB | |
| Size of the `.wasm` file with the pack embedded | 7.5 MB, 1.7 MB with gzip | |

The final state hash on `wasm32` equals the native one. These figures come from a worker agent's
scratch program while other work ran on the machine, so they are upper estimates. A browser was not
measured.

## For the owner of `turn_engine`

The `turn_engine` design names the native batch runner as the Tier 2 caller of the engine.
`standard_ai::run_match` is a Tier 2 caller on `wasm32` as well: the harness test of the recorded
three-round hash runs it there.

## For the owner of `scenario_schema`

`cargo clippy --workspace --all-targets --all-features -- -D warnings` fails with
`clippy::needless_bool` in `crates/scenario_schema/src/bin/open_hex_scenario.rs` (line 307 at the
time of writing). This cut does not change that crate. Its own lint gate therefore runs the
workspace without `--all-features` and the two crates of this cut with it.

## Measured cost on the real pack (goals G-7 and G-8)

Native release build on the build machine (Ryzen 5 3600X, 12 threads), eight recorded seeds,
`standard-ai-batch --timings --verify-replay`. Other programs were running, so the figures are
upper estimates.

| Figure | Measured | Goal |
| :--- | :--- | :--- |
| Median power turn, per game | 0.12 to 0.16 s | at most 0.5 s |
| Worst power turn, per game | 0.44 to 0.85 s with one worker, up to 1.31 s with four | at most 3 s |
| One game on one thread | 103 to 160 s | at most 10 minutes |
| Batch of eight games, one worker | 1,310 s | |
| Batch of eight games, four workers | 383 s, which is 0.29 of the time with one worker | at most half |
| Output of the two batches | byte for byte equal | equal |

All eight games ended with a victor and replayed to the same hash without the AI.

## What the practical checks found

**The tool, used as an operator would use it** (release build of `standard-ai-batch`):

* Two games to round 12 with round digests, replay check and timings, in `text` and in `json`.
* Two whole games with seeds that are not among the recorded ones (7 and 8): once from the packed
  `.openhex` archive with two workers, once from the scenario directory with one worker. The two
  outputs were byte for byte equal, and each game replayed to the same hash.
* Bad input: a seed that is no number, a repeated seed, a range written backwards, a list over
  4,096 games, a scenario path that does not exist, zero workers, an unknown format, a missing
  required flag. Each gave exit code 2, nothing on standard output, and a message that names the
  entry and says what to write instead.
* After the code review the message for a scenario path was split in two and tried again. A path
  that cannot be read (it does not exist, or it is neither a directory nor a regular file, such as
  a named pipe) tells the operator to name a scenario directory or an `.openhex` archive. A path
  that can be read and holds a faulty pack (tried: a wrong `schema_version`, and a file that is no
  archive) says `correct the pack`. All five cases gave exit code 2, and a named pipe no longer
  makes the tool wait.

**What was unclear, and what was done about it:**

* A result line printed `VP 640 to 410` and left the reader to know which side comes first. Each
  figure now stands behind its side: `VP allies 635, axis 295, ground attacks allies 3, axis 5`.
* Timings are printed in microseconds (`power turn median 118318 us`). They are left so; the
  reader divides by a thousand for milliseconds.
* **The tool and the gym date an event at the change of a round one round apart.** When the last
  power of round 107 ends its turn and the game is decided, the engine's round counter already
  reads 108. The tool reports from that counter: `allies win in round 108`, Italy fallen in round
  108, and a last digest line for round 108 without attacks. The gym dates the same events to round
  107, the round of the power turn that caused them. Both follow their own designs. Use the gym's
  dating when a round is compared with a date of the war; `ai_play_quality` should decide whether
  the tool's record changes.

**The standing-order summary** was accepted by the TypeScript validator (see above), and the cost
figures are in the table above.

## One game, read: seed 1939 on the real pack

The account comes from the tool's round digests (`--round-digests --format json`) and from the
gym's record of the same game (`ai-gym play --allies self --axis self`), which lists who took which
victory hex when. Both gave the same final hash.

**Result:** the Allies win in round 107 with 1,060 victory points to 0.

| Rounds | What happens |
| :--- | :--- |
| 1 to 10 | Germany and the Western Allies attack each other at once: 168 Axis and 108 Allied ground attacks. The Allies take Munich in round 8 and Vienna in round 9; the Axis retakes Munich. Germany's army falls from 88 ground units to 38. Warsaw never changes hands in the whole game. |
| 11 to 30 | Narvik, Oslo and Copenhagen pass from neutral to Allied control in round 16; Reykjavik, Amsterdam and Brussels in round 18. The Allies take Kiel (19), Essen (23) and Hamburg (30). Germany is down to 12 ground units. Italy is at war from round 22 and takes Marseille (23) and Lyon (25, again in 30), both without a defender. |
| 31 to 55 | Budapest, Bucharest and Sofia pass to the Axis; Athens and Belgrade to the Allies. The Allies take Tripoli (33). Brussels falls to the Axis and Belgium capitulates (38); Brussels is retaken (51). The USSR is at war from round 50. Koenigsberg falls (52), Bucharest (55). |
| 56 | Berlin, Prague and Munich change hands in one round and Germany capitulates. |
| 57 to 107 | Italy fights on alone for 51 rounds. The Axis makes its last ground attack in round 77. Milan falls (69), Rome (99). Italy capitulates in round 107; Naples, Taranto and Tobruk change hands in that round. |

**Figures of the game:** 940 ground attacks, 24,380 applied actions, no action refused by the
engine, 7,329 objectives that the executor degraded, and 13 victory hexes lost while no ground unit
of the losing side stood on them. The rounds are those of the gym's record (see the note on dating
above).

## Faults of play, as the start of `ai_play_quality`

Each of these was seen in the game above or in the other seven recorded games.

1. **Poland does not always fall.** In six of the eight games Poland capitulates between rounds 11
   and 17. On seeds 1939 and 1941 it never does. The harness test for "Poland capitulates by round
   26" was removed from this cut with the goal clause; it belongs to the history milestones.
2. **The Western Allies invade Germany at once.** They attack from round 1 and take Munich and
   Vienna by round 9. Germany faces west and east at the same time with no weight anywhere and has
   lost most of its army within 20 rounds.
3. **The war has no shape.** Germany capitulates in five of the eight games (rounds 31, 56, 74, 80
   and 84) and France in four (rounds 32 to 42). On two seeds the Axis ends with 0 victory points.
4. **The USA never fights.** It makes no ground attack in any of the eight games. In six it is at
   war from round 61; on seeds 1939 and 1941 it is never at war. Its units cannot cross the sea
   (next point).
5. **No army moves by sea.** No invasion of Norway, none of Britain, none of Italy from Africa, no
   landing in France. Tobruk falls only in the last round. This is the first work of
   `ai_play_quality` (design §3.3).
6. **Victory hexes are left empty.** Thirteen were lost without a defender; Marseille and Lyon fell
   to Italy that way.
7. **The British army grows and waits.** It rises from 72 to 106 ground units and makes 66 ground
   attacks in 107 rounds.
8. **The end drags.** After Germany falls, Italy holds out for 51 rounds without attacking.
9. **The results swing widely with the seed.** Final scores of the eight games, Allies to Axis:
   1,060–0, 470–590, 1,020–0, 905–155, 540–520, 755–305, 925–135, 595–465. One game is an Axis
   victory.
10. **Many degraded objectives.** The executor degraded between 7,300 and 16,200 objectives per
    game, which says that the planners often ask it for something it cannot do as asked.

11. **A far unit can stall on the way to a capture target.** Found by the code review by reading,
    not seen in a game: a free unit is ordered straight at a capture target however long its land
    route is, while the executor guides a unit only within 16 hexes of its goal. Where the route
    needs a detour, for example around a bay, such a unit does not march. The advance rule already
    avoids this with a point at most 12 hexes ahead; the capture rule should do the same. The fix
    changes a decision of the AI, so it was left for the cut that judges each change by a
    tournament (`crates/standard_ai/src/theater/ground_orders/capture.rs`, `capture_targets`).

Pack and rule questions that came up and were not settled here: the manpower cost of units, the
USA's iron, fuel, that the executor attacks at any odds, Germany's capitulation threshold, and
France's overseas land.

## What was not verified

* Only Linux on x86_64 was used. No browser run was made; `wasm32` was run under Node only.
* The `wasm32` turn times are from one seed and one run.
* Nobody has played against the AI.
* The orchestrator's own use of a standing-order summary was not exercised; only its validator and
  its store were.
