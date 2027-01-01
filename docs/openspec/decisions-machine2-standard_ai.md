# Machine 2 decision ledger: `standard_ai` (Cut 13)

Every entry is an Elephant decision made under the user's delegation, never human approval. Blind reviewers do not read this file.

### DEC-M2-114 — Design discovery answers (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** High (sets what the computer player does in the first playable release)
- **Decisions:**
  1. **Shape of the interface.** Pure planners from `FowView` (strategic candidates, theatre plans), a turn player that applies them through any `SimulationEngine`, and a native match runner. Reason: the TypeScript `FallbackPolicy` seam passes a view and a role topology but no engine, so planners must work without one; `tactical_executor` applies unit actions itself, so the turn player must too. Alternative: one function that returns a list of actions for the caller to apply; rejected because the executor cannot return unapplied unit orders.
  2. **The turn player does not end the turn.** The caller calls `end_turn`. It accepts any entry stage, because the orchestrator's fallback can arrive after strategic actions are committed.
  3. **Legality.** Every candidate goes through `validate_action`; refused candidates are dropped and counted. The guarantee is zero applied refusals and zero poisoned sessions; the drop count is reported, with no threshold.
  4. **Decisions and diplomacy.** The AI answers every decision with its default option and never declares war or influences a minor. Reason: the pack starts wars by dated events, and a war begun by order sets no decision flag (Cut 17 hand-off notes).
  5. **No sea transport or landings in this release.** Stated openly as a deferred option: the USA and the UK do not reach the continent by sea.
  6. **Theatres follow the enemy.** A theatre with no hostile hex in reach advances its free units toward the nearest hostile victory hex by land. Reason: without this, German army groups would stop in Poland and the game would have no campaign in the west. No `ReassignCommand`.
  7. **Standing orders.** A Rust `StandingOrderSummary` with the JSON shape of the TypeScript `StandingDirectivesSnapshot`, caps taken from `packages/agent-prompts-and-memory/src/constants.ts` (32 theatres, 1,024-byte texts). Prior orders keep their posture and priority per theatre. No change under `packages/`; the type export is left to `wasm_bridge`.
  8. **Random streams.** `sim_core::AiRngKey` only, used to break exact ties. Planner steps start at 2^32 so they never share a key with the executor, which restarts its steps at 0 for the same role.
  9. **Batch.** Standard-library threads, no new crate. Summaries sorted by `(scenario_id, seed)`; duplicate jobs refused.
  10. **Goal that the AI fights a war (G-4).** Includes "Poland capitulates by round 26 in every recorded-seed game" (one year of game time; history took three rounds). Risk: the heuristics may need tuning to meet it. If the rule crates make it unreachable, the build raises a design amendment and does not weaken a test silently.
  11. **Full games run in a release build.** The full 150-round tests are marked to run only in release, with an explicit command in the verification plan, because a debug build is too slow. A shorter game runs in debug.
  12. **Mocked staff-cycle run.** Stays with `web_client`, as the Cut 17 design says; it is TypeScript work. The Cut 17 hand-off note that gave it to this cut is corrected in this cut.
  13. **Evaluation scope.** None: the cut has no language-model behaviour.
  14. **External versions and probes.** No external service, no new third-party crate; no probe needed.
- **Stage approvals:** Stage 1 (problem and goals), Stage 2 (architecture, interfaces, scope) and Stage 3 (deliverables and verification) approved by the Elephant; the draft was promoted to `design.md`. Structure check and link check exit 0.
- **How to Revisit:** `docs/openspec/specs/standard_ai/design.md`; the design review that follows.

### DEC-M2-115 — Design review iteration 1: triage (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** High
- **Review:** iteration 1 verdict BLOCKED: 3 blockers, 19 majors, 24 nits (46 findings). ReviewDispatch: `batch; peak 4/4; eligible 7; delivery`.
- **Dispositions:** 28 ACCEPTED, 8 ACCEPTED (MODIFIED), 7 DEFERRED_TO_IMPLEMENTATION, 3 REJECTED.
- **Blockers:**
  1. REV-001 (carried standing orders froze every posture): ACCEPTED (MODIFIED). Only a High Command summary at most 3 rounds old binds a theatre's posture; the runner passes no prior orders.
  2. REV-002 (G-4 asked the USA for a ground attack it cannot make): ACCEPTED. The ground-attack clause applies to powers with land contact in 10 rounds or more.
  3. REV-003 (production rule needed starting force shares no planner can read): ACCEPTED (MODIFIED). Fixed target shares (ground 60%, air 20%, naval 20%) against the power's current forces in the view.
- **Majors accepted as proposed or modified:** REV-004 (priority 1 to 5 with a rule), REV-005 and REV-006 (new `plan_theater_directives`, run after strategic actions), REV-007 (`run_match` on every target), REV-008 (planner computes the land route and gives one near objective per turn), REV-009 (costliest affordable type), REV-010 (approach step for convoy missions), REV-011 (a prior summary is a hint, never an error), REV-012 (caps that add up, truncation rule), REV-013 (leave the strategic stage on error), REV-014 (list of allowed engine methods, wrapper test, canary test), REV-015, REV-016, REV-017 (text output), REV-018 (`--features cli` test command), REV-019 (`--timings` on standard error), REV-020 (measure early; amendment on a miss; never cut a turn by the clock).
- **Rejected:** REV-021 (unverified `serde_json` advisory: outside this cut, already passed to the integration branch), REV-039 (reopens the required AI random stream), REV-044 (the structure check needs both columns).
- **Deferred to implementation:** REV-032 to REV-038 (dependency list, harness function name, pack loader, source of the scenario identifier, coverage field, recorded-hash update rule, progress output).
- **Nits accepted:** REV-022 to REV-031, REV-040 to REV-043, REV-045, REV-046.
- **Next:** the design changed materially, so the review runs again (iteration 2 of at most 3).
- **How to Revisit:** `docs/openspec/specs/standard_ai/goldfish_review_report.md`.
- **Remediation (added after the batches ran):** four batches through the design remediator, each acknowledged, then a closing audit with status SUCCESS. Batches 2 to 4 refined REV-001, REV-002, REV-003, REV-008, REV-019, REV-023, REV-025, REV-042 and REV-043 where the remediator found gaps: reach is by land route; force counts include queued items; each unit traces its own route; a bound posture sets its objectives; `run_batch_timed` carries timings; sea duties are handed out anew each turn to the nearest free task force, and one is assembled only when none is at sea; one tier per row in §4.2. Open point taken to round 2: a distant task force may stall on a long sea move.

### DEC-M2-116 — Design review iteration 2: triage (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** Medium
- **Review:** iteration 2 verdict PASSED: 0 blockers, 14 majors, 40 nits (54 findings, REV-047 to REV-100). ReviewDispatch: `batch; peak 4/4; eligible 7; delivery`.
- **Dispositions:** 36 ACCEPTED, 12 ACCEPTED (MODIFIED), 3 DEFERRED_TO_IMPLEMENTATION, 3 REJECTED.
- **Decisions that change behaviour or an interface:**
  1. REV-047: the orchestrator's fallback seam uses the planners, not `play_power_turn`; the wiring is `wasm_bridge`'s; the summary of the strategic call is provisional.
  2. REV-049: after an engine error in the strategic stage the turn player tries `finish_stage2` once and makes no other call; only the runner confirms poisoning.
  3. REV-050: four summary fields are optional for failed games.
  4. REV-051 and REV-052: the planner traces sea routes itself; air wings rebase in hops within ferry range.
  5. REV-053: one table of air orders per class and case.
  6. REV-055 and REV-056: a garrison is the unit already on the victory hex; garrisons stay out of objectives and are entrenched before the executor call; `plan_theater` returns `TheaterOrders`.
  7. REV-057: at war, upkeep, research, industry and refit together may spend at most 40% of capacity (tuning).
  8. REV-058: order of units under the executor's caps; `units_without_orders` in the report; production skips a full theatre.
  9. REV-060: round digests carry attacks per side and the nations that fell.
  10. REV-083: new error code `WorkerFailed`.
- **Rejected:** REV-078 (summary copy on the error type), REV-084 (synthetic late-game timing: the timings already cover whole games), REV-088 (a test for a one-sentence document correction).
- **Deferred to implementation:** REV-090 (route search), REV-091 (objective kind for advances), REV-092 (active-route test from the view).
- **Re-review:** none. Two rounds have run; round 2 raised no blocker, and its accepted changes clarify rules and contracts without changing the shape of the design. This uses the discretion to cap design reviews.
- **How to Revisit:** `docs/openspec/specs/standard_ai/goldfish_review_report.md`.

### DEC-M2-117 — Build start: working plan and interface skeleton (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** Medium
- **Plan:** skeleton of the public interface first, then tests by the Red worker, then code in the order turn player and runner, strategic planner, directive and theatre planners, batch and tool, real-pack game. Cost (G-7) and "the AI fights a war" (G-4) are measured on the real pack as early as the runner plays.
- **Skeleton choices not fixed by the design:** `MatchOutcome::Victory.side` is `sim_core::PlayableSide` (what `victor()` returns); `StandardAiErrorCode` serializes in `SCREAMING_SNAKE_CASE` like the sibling crates' error codes; `MatchOutcome` serializes with a `kind` tag; `MatchSummary::failed_before_start` is a public constructor shared by the runner and the harness; `TimedMatch` and `MatchTimings` are native only.
- **Verification command changed:** design §4.3.1 names `cargo clippy --workspace --all-targets --all-features -- -D warnings`. That command fails at `HEAD` before this cut on `clippy::needless_bool` in `crates/scenario_schema/src/bin/open_hex_scenario.rs:307`, an earlier crate that INV-10 forbids this cut to change. This cut runs `cargo clippy --workspace --all-targets -- -D warnings` and `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -- -D warnings` instead, and reports the fault to the owner of `scenario_schema`.
- **How to Revisit:** `crates/standard_ai/src/lib.rs`; this file.

### DEC-M2-118 — Test audit iteration 1: triage and a design amendment (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** Medium
- **Audit:** `CHANGES_REQUESTED`: 1 blocker, 19 majors, 13 nits on revision `c5cba1e`. ReviewDispatch: `batch; peak 4/4; eligible 4`.
- **Design amendment (cut-local, §2.3.2 and §2.2.5), raised by TEST-004, TEST-003 and TEST-007:**
  1. A task force is free for a duty only if it holds at least one ship suitable for that duty. The text before allowed a lone submarine to take an escort duty.
  2. `power_activity` holds one entry per major power, in identifier order.
  3. A job whose engine cannot be created fails with `EngineFault`.
  Options considered for (1): amend the text (chosen); keep the literal text and change the tests, which would send unsuitable ships on duties; drop the class rule for task forces at sea, which contradicts the assembly rule.
- **Accepted as written:** TEST-001 (blocker), TEST-002, TEST-005, TEST-010, TEST-011, TEST-012, TEST-014, TEST-016, TEST-017, TEST-020, TEST-021 to TEST-031.
- **Accepted in a smaller form:**
  - TEST-006: victory points compared with a replay; last digest against the final totals; a game at peace and a war out of reach; one hand-played short game for the summed counters.
  - TEST-007: the code of a failed start is asserted; `GameDidNotEnd`, `WorkerFailed`, `IntegerOverflow`, `ReplayMismatch` and a fault in mid-game need an engine seam that the public interface does not have, so the test file records them as not reachable and the code review reads those paths.
  - TEST-008: one table: both thresholds at and just below, reach at and one past its limit, a cut-off own unit, an enemy outside the counting distance, unequal combat values.
  - TEST-009: without the repeat of the minor and allied cases for ports and airfields.
  - TEST-013: all listed cases, similar ones in one table.
  - TEST-015: control without outdated units; a port ship only if the engine refits ships.
  - TEST-018: items 1 to 4; the mismatch line needs the seam refused under TEST-007.
  - TEST-019: the victory during a theatre's orders only if a small scenario can produce it.
- **Build plan notes taken:** TEST-032 (a throwaway `wasm32` shim for the timing and the summary check), TEST-033 (cost is read before tuning and recorded in the hand-off notes).
- **How to Revisit:** `docs/openspec/specs/standard_ai/test_audit_report.md`.

### DEC-M2-119 — Test audit iteration 2: triage and a second small amendment (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** Low
- **Audit:** `CHANGES_REQUESTED`: 1 blocker, 4 majors, 4 new nits on revision `221d8f9`; 27 of the 31 earlier test findings closed. ReviewDispatch: `batch; peak 4/4; eligible 4`.
- **Design amendment (cut-local, §2.3.1 rule 3), raised by TEST-035:** the queue length counts only items that can get the engine's full per-item spending for a turn. Options: add the clause (chosen, it is the reading the test and a sensible planner share); accept both rounded lengths in the test (weaker).
- **Accepted as written:** TEST-034 (blocker: the live-view fault case enters in `LiveExecution`), TEST-036, TEST-037, TEST-038, TEST-039 to TEST-042.
- **Build plan:** TEST-032 and TEST-033 are now in the plan text (a throwaway `wasm32` shim for timing and the summary check; cost read with full heuristics before tuning, figures kept in this ledger and in the hand-off notes).
- **How to Revisit:** `docs/openspec/specs/standard_ai/test_audit_report.md`.

### DEC-M2-120 — Test audit approved, Confirmation 1, test lock (`standard_ai`)
- **Authority:** Elephant decision, never human approval (delegated by the user)
- **Cut:** `standard_ai`
- **Impact:** Low
- **Audit:** iteration 3 `APPROVED` on revision `66c2ef5`: 0 blockers, 1 major (TEST-043), 1 nit (TEST-044). ReviewDispatch: `batch; peak 4/4; eligible 4`. Both were fixed by the Red worker; I checked its diff (one added test, one shared counter, no assertion weakened).
- **Confirmation 1:** proceed to implementation and practical verification.
- **Test lock:** 38 files at commit `083a9fb`; 186 tests in `crates/standard_ai/tests`, 15 in `crates/europe_atlantic_harness/tests/ai_*.rs`. Red state before the lock: 0 passed, 186 failed.
- **Implementation method:** production code is written by Opus workers on separate files, and I integrate, verify and commit (the same disclosed deviation from "the Elephant writes the code" as in Cut 17, under the user's model rule). First pair: turn player, runner, batch and tool; situation analysis, directives, standing orders and ground orders. Second pair: strategic planner; air and naval orders.

## DEC-M2-121 — First full game on the released pack: machinery sound, play poor; a once-over of the heuristics before Confirmation 2

**Elephant decision, never human approval** (the user saw the game and asked for a once-over of the AI as a whole).

**Evidence (seed 1939, native release, one thread, replay verified):** the game runs 150 rounds and ends in an Allied victory on points (1,015 to 45); 36,093 actions, 940 ground attacks, 0 dropped candidates, 13,601 degraded objectives; power turn median 124 ms, worst 1.41 s; game 175 s. G-7 cost is met. G-4 is not: Poland never capitulates, Germany's ground units fall from 85 to 15 by round 28 and to 0 by round 91, France takes the Rhineland and Munich by round 8, the USA never leaves America.

**Cause found so far:** the executor attacks every adjacent enemy under `Offensive` and `Balanced` whatever the odds, and the engine's exchange favours the defender (infantry against fresh infantry on plains loses about 28% for 15% inflicted; against an entrenched unit in a city about 50% for 8%). The theatre rules assign every free unit to capture targets, so weak units attack until they are destroyed; Germany attacks on two fronts at once; its production (28 orders in 150 rounds) does not replace the losses.

**Decision:** the implementation is checkpointed as it passes the locked tests; before Confirmation 2 each layer (ground, economy, air and sea) is examined against real games, rule changes are tried in separate worktrees, and what works enters the design as a cut-local amendment with tests through the Red worker (Step 4.5).

## DEC-M2-122 — Elephant failings: drawbacks accepted in writing that harm play

**Recorded at the owner's request on 2027-01-01. These are failings of the Elephant (Machine 2), not of the reviewers.** In each case below the Goldfish review did its job: it pointed out the gap. It was the Elephant's job to see that the gap would make the game bad, and the Elephant instead closed the finding by writing the gap down as accepted. None of these choices was put to the owner as a decision; each was recorded only in this ledger as an Elephant decision.

**The root failing:** it was the Elephant's job to make "a playable, believable game on the real map" an explicit goal of each design, and it never did. The goals it wrote for `standard_ai` asked for legal turns, games that end, determinism, a few activity counts and a cost budget; the scenario's goals asked for a valid pack and a plausible start position; none asked that the result be worth playing. Every later choice, and every review finding, was then judged against goals that a bad game could meet. The reviewers can only hold a design to the goals it states, so a missing goal is the author's fault and not theirs.

**How it showed in triage:** the Elephant judged each design by "the document is consistent and the games finish", not by "a person would want to play this". Where a finding offered a real fix beside "accept it in writing", the Elephant took the writing. This also broke a rule the owner had already given ("MVP means few features, not a shrunken game"; the first map proposal of 64 × 42 hexes was the same fault).

| # | Cut | Drawback accepted | Review finding | Fix the reviewers offered | What the Elephant did | Effect on play |
|---|---|---|---|---|---|---|
| 1 | 13 `standard_ai` | The AI never moves ground units by sea: no transport, no landings. | REV-002, blocker | Narrow the attack goal to powers with a land route, **or** bring minimal sea transport into scope | Narrowed goal G-4, so the USA was exempt | The USA is at war for 90 rounds and never leaves America; the UK cannot return to the continent. The owner's judgement: an unplayable game. |
| 2 | 17 `europe_atlantic_scenario` | No trade with minor nations; no Swedish ore for Germany. | REV-062, major | Add a line saying it is not modelled | Added the line | Not yet measured; Germany made 28 production orders in 150 rounds. |
| 3 | 17 | Ground units cannot cross a strait drawn as sea hexes. | REV-033, nit | Add one sentence accepting it | Added the sentence | With failing 1, Sicily, Copenhagen and Britain can never be taken by the AI. |
| 4 | 17 | When France capitulates, Germany receives French North Africa and the French fleet is removed. | REV-027, nit | Accept it in writing, **or** add an event that transfers North Africa | Accepted it in writing | Not yet seen in a game (France has not fallen in one). The rule is in `campaign_and_events`. |
| 5 | 10 `naval_and_air_ops` | No supply by sea: a landed unit is out of supply until it takes a port, city or depot. | REV-025, major | Add a deferral row, **or** assign the work to a named cut | Added the deferral row | Makes landings hard; matters now that landings come into scope. |
| 6 | 10 | AI commanders strike with carriers only at distance 1. | REV-068, nit | Add a deferral row | Added the row | Not yet measured. |
| 7 | 10 | Ships in port cannot be attacked. | No finding located | — | The Elephant's own deferral | Not yet measured; a fleet that never sails is safe. |
| 8 | 17 | Balance declared a non-goal ("a plausible 1939 position, not a tuned game"); the start position was never played. | None: no game existed for reviewers to run | — | The Elephant's own non-goal | In the first full game Germany cannot beat Poland. How much of that is the pack's numbers and how much the AI's rules is being measured. |

Other deferrals of the Cut 13 design that were accepted without a game to test them and may prove to be the same failing: no movement of units between commands, no return of damaged task forces to port, no new military factories, no repair of infrastructure, default options for every decision.

**What changes:**
0. Playability becomes a stated goal: the `standard_ai` design gets a goal that full games on the released pack show competent, believable play by every power (with measurable checks taken from the once-over), and the designs of Cuts 14 to 16 each state what a player must be able to do and see, before any other goal.
1. The bar for every design choice in the remaining cuts is whether the finished game is worth playing on the real map, and a finding is closed by "accepted in writing" only when the Elephant can say why play does not suffer.
2. A drawback that removes something a player would expect of the game is put to the owner as a decision, not settled in the ledger.
3. Sea transport and landings come into scope of Cut 13 (both transport to a friendly coast and opposed landings).
4. Items 2 to 8 and the other deferrals are being tested against real games in the once-over of DEC-M2-121; what harms play is fixed where the cut is Machine 2's (the scenario pack, the naval and air rules, the AI) and reported to the owner with evidence where it is Machine 1's (item 4).
5. These failings are carried into the final cross-cut MVP report.

## DEC-M2-123 — The owner's redirection: believable WW2 play first, a gym of AI versions, simulation faults before versions

**The owner's instructions of 2027-01-01 (human direction, recorded here; the choices under "Elephant decisions" are the Elephant's):** change the AI design to put realistic play of the war first: AIs that challenge a human and that, playing each other, give an approximate replay of WW2; scenario bonuses may be adjusted for that (reserves near threatened cities and the like); use the setup as a gym: tournaments between AI versions, one commit per version, simulation faults fixed before further versions, major new features through the SDD-EGM process; the gym is worth a subsystem cut of its own; the other machine should be able to submit version candidates without interfering; note any other cut that must change; Cuts 14, 15 and 16 are on hold ("this AI cut may be large enough by itself").

**Elephant decisions:**
1. Third mid-build amendment of the `standard_ai` design, part 1 (this commit): purpose statement; goals G-9 (history milestones H-1 to H-12, each in 6 of 8 recorded seeds), G-10 (competence checks C-1 to C-5), G-11 (pairing margin against earlier versions), G-12 (armies cross the sea); a rule against silent narrowing of these goals; `AI_VERSION`, `doctrine.md`, `versions.md` and the candidate rule (§2.2.9); sea movement, pack changes and corrections of simulation faults in scope; INV-10 reworded accordingly; unit tests no longer pin one version's tables. Part 2 follows with the doctrine (§2.3) and the sea rules from the once-over of DEC-M2-121; the whole amendment then goes back to Goldfish review as a material change.
2. The gym is Cut 18 `ai_gym`: its own crate, branch `cut-18-ai-gym` off `cut-13-standard-ai`, through design, review and build before AI version 2. It uses of `standard_ai` only `play_power_turn`, `TurnOptions` and `AI_VERSION`, keeps its own referee record, and builds a seat from the content of `crates/standard_ai` at a revision laid over its own simulation baseline, so a candidate is a branch that changes only that directory. `docs/openspec/architecture_brief.md` is not edited on this branch (standing rule); the new cut is reported to the owner for the roadmap.
3. `AI_VERSION = 1` marks the first implementation as the weakest reference.
4. Reading of "fix issues with the simulation ASAP": faults in this machine's cuts and in the earlier rule crates (Cuts 1 to 9) are corrected on this branch with a test in the owning crate and a line in the hand-off notes; faults in `campaign_and_events`, `turn_engine` and `match_protocol` are reported with evidence and not changed. The owner was told this reading and may correct it.
5. Other cuts known so far to need a change or a report: `europe_atlantic_scenario` (pack and its design's balance non-goal), `naval_and_air_ops` (supply of landed units, to be judged), `tactical_executor` (attacks at any odds: worked around in the planner first, reported as a candidate fault), `campaign_and_events` (a fallen France hands North Africa to the conqueror and removes the fleet: report to Machine 1).

## DEC-M2-128 — Once-over of the ground war and of air and sea: results, faults, order of work

Two of the three once-over workers of DEC-M2-121 have reported (the economy worker is still running). Their patches are candidates for AI version 2 and are not applied. Condensed reports and patches are in the session scratch directory (`cut13/onceover/ground_report.md`, `airsea_report.md`, `ground.patch`, `airsea.patch`, `airsea-hooks.patch`); they must be re-made from this entry if that directory is lost.

**What the workers measured (seeds 1939 to 1942, each worker's patch alone):**
* Ground: units lost in their own side's turn fall from 967 to 82 over four games and enemy units destroyed rise from 535 to 1,188. Warsaw falls in rounds 9 to 17 in every seed. Germany keeps about 70 ground units at round 26. The USSR still takes Berlin in rounds 71 to 87, the Allies win every game on points (about 650 to 400), and Italy, not Germany, takes Paris.
* Air and sea: air commands acted after all ground theatres, so air support reached 3 of 1,051 German attacks. With air and naval commands acting first, 44 to 57% of attacks have support. Transport to a friendly coast lands 59 to 92 British and 5 to 7 American units per game; the USA first has land contact in rounds 69 to 71.

**Faults outside the AI, in order of weight:**
1. **Pack (mine, Cut 17): Poland and the six major powers cannot capitulate.** Capitulation needs the capital lost and morale at or below the threshold; only events change morale. Poland starts at 7,500 with a threshold of 7,000 and no event lowers it; France (6,500 / 5,000), Germany (8,500 / 1,500), Italy (6,000 / 3,500), the United Kingdom, the USA and the USSR have the same gap, and only three events lower a major's morale (Suez, Moscow, Naples). Finland, Greece, Norway, Sweden, Switzerland and Turkey are blocked too. Fix in the pack: Poland's threshold, and one-shot morale events for the loss of each major's key cities, so that a nation falls when it has lost what mattered. Milestones H-1, H-3, H-9 and H-11 cannot be met without this.
2. **Executor (`tactical_executor`, an earlier cut): it attacks any adjacent enemy under an attacking posture.** The ground patch works around it by always handing the executor the defensive posture and naming the targets. That hides the theatre's real posture from the executor; a rule change in the executor (attack only named targets when the plan says so) would be cleaner and is a candidate correction.
3. **Pack: no strait edges, so every island is closed to ground units** (Britain 60 victory points, Ireland 20, Malta 20, Scapa Flow 15, Reykjavik 10, Copenhagen 10, North America 90). Only sea movement opens them.
4. **Pack or economy: German manpower, not industry, is the limit** (about 450,000 down to 15,000 by round 18 with industry unused). To be judged after the economy report.
5. **Combat modifiers are private to `ground_and_supply`**, so the planner's forecast repeats them. Export them there instead of copying.
6. **Interdiction has no effect at the pack's numbers** (a wing gives 4 or 10 points, 50 are needed) and strategic bombing damage is permanent because nothing repairs it.
7. **Fuel:** the United Kingdom, France and Italy run out by rounds 60 to 80.

**Locked tests that the patches break:** 7 (ground) and 4 (air), all tests that pin one version's tables. They are reworked through the Red worker when version 2 is made (Step 4.5), into tests of doctrine principles.

**Order of work (Elephant decision):** (1) finish the gym's design review, then build the gym; (2) pack fault 1 first of the simulation faults, on `cut-13-standard-ai`, with the harness hashes re-recorded; (3) AI version 2 = ground patch + air and sea layer patch + the two hooks (air first, transport to a friendly coast) + the economy worker's changes, integrated and judged by the gym against version 1; (4) opposed landings, by the rule the air and sea worker drafted, as version 3; (5) the design's part 2 (doctrine and sea rules) written from what versions 2 and 3 actually do, then its review.

## DEC-M2-130 — Once-over of the economy: results and two Elephant decisions

The economy worker has reported (condensed report `cut13/onceover/economy_report.md` and `economy.patch` in the session scratch directory). Before, the planner bought the costliest type it could pay for (Germany 31 battleships and no infantry over four games, the USA 164 battleships), left two thirds of British and Soviet capacity unused and let British and American industry run out of iron. The patch gives a usable mix, keeps factories supplied, repairs industry and sends new units to the front. The Allies still win every game.

**Faults outside the AI, added to the list of DEC-M2-128:**
8. **Pack: manpower stops every land power from replacing losses.** An infantry corps costs 30,000 manpower; Germany earns 11,950 a round and is below 22,000 by rounds 7 to 18. A scratch trial with ground manpower costs divided by three kept a German army of 74 to 79 corps at round 60 instead of 21 to 27. The value is not tuned; yearly call-up events are an untested alternative.
9. **Pack: the USA's factories need 30 more iron a round than its mines yield**, and France, Italy and the United Kingdom run short of fuel by rounds 35 to 80.
10. **AI cannot move units between commands or overseas**, so 65 to 100% of new British and American ground units never leave their arrival hex (joins fault 3).

**Elephant decisions:**
1. **The worker's decision rule is not adopted.** It makes Germany decline the attack on the USSR whenever an enemy is in reach by land, which kept a German army alive and removed the Eastern Front from every game. A war without the Eastern Front is not an approximate replay of the war, so this is not a drawback to accept. The cause is treated instead: the pack's manpower (fault 8) and the ground rules must leave Germany strong enough in 1941 for the attack that the pack's event orders.
2. **"Transports are never built" is not adopted either**; the air and sea worker showed that the lack of transports is the limit on American land power. The type choice must value transports for a power whose enemies are only overseas.
3. Before adoption of the rest: count fuel upkeep when choosing wings and ships (Germany's fuel falls below 500 by rounds 26 to 33 with the patch) and cap airborne corps.

**Locked tests the economy patch breaks:** 8, all pinning version 1's tables; reworked with the others when version 2 is made.

## DEC-M2-145 — The owner splits the AI work: `standard_ai` is finished as the functional AI, play quality becomes the cut `ai_play_quality`

**The owner's decision of 2027-01-01 (human direction, recorded here):** the owner agreed to the proposal to finish Cut 13 as "interface and legal play" with AI version 1, so that the browser cuts (14 to 16) can start, and to make "playable as opposed to functional AI" a cut of its own. The owner approved the name `ai_play_quality` and the order "steps 1 to 5": split the design, record the three-round hash, run the full games, measure the cost goals, close the build and push. The owner was told beforehand that the test "Poland capitulates early" would move to the new cut if version 1 failed it.

**Evidence before the amendment (release build, the eight recorded seeds, 403 s as one batch with replay verification):** six of the seven full-game tests pass: every game ends with a victor, every game replays to the same hash, a repeated game is equal, powers at war produce and do research, powers with land contact attack. `poland_capitulates_early` fails: on seed 1939 Poland never capitulates, because version 1 does not take Warsaw.

**Fourth mid-build amendment of the `standard_ai` design (Elephant decisions, never human approval, within the owner's decision above):**
1. Goals G-9 to G-12, the history milestones H-1 to H-12, the competence checks C-1 to C-5, the version log, the doctrine document, the candidate rule, movement of armies by sea, pack changes for the sake of play and corrections of simulation faults leave the design. They are kept unchanged in `docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md` as input for that cut's design.
2. G-4 loses the clause "Poland capitulates by round 26". It is a measure of play, version 1 does not meet it, and milestone H-1 of the new cut (rounds 2 to 5) is stricter. This narrows a goal of this cut; it is done on the owner's decision and is reported to the owner as such. The locked test that checks the clause is removed by the test author under the amendment procedure.
3. The design now says in its purpose, its goals and its non-goals that a verified `standard_ai` means an AI that functions and not an opponent worth playing, and that every report on the product must say so. Movement of armies by sea is listed as a fault of play owned by `ai_play_quality`, not as an accepted limit (the lesson of DEC-M2-122).
4. §2.2.9 keeps three promises (version number, stable entry point, a version stands alone), now names the report and error items the gym reads, and adds that a change to a public signature or serialized type of §2.2 is an amendment for every consuming cut, which protects `wasm_bridge` from later AI versions.
5. INV-10 returns to its narrow form; §3.1 names the two pieces of work that ride on this branch without being part of the cut (`ai_gym`, and the capitulation correction of DEC-M2-143).
6. The tests of this crate pin the rules of version 1; reworking them for a later version is work of `ai_play_quality`.
7. `ai_play_quality` is registered in `docs/openspec/architecture_brief.md` (Section 3 graph and Section 5, status Proposed, depends on `standard_ai` and `ai_gym`) under the owner's permission of 2027-01-01 to edit the brief. The cross-references of the `ai_gym` design that pointed at the moved goals now point at the new cut.

**Checks:** structure and link checks of both designs exit 0. The amendment changes no behaviour that a remaining test covers except the removed clause of G-4. As a material change it goes to one Goldfish review.

## DEC-M2-146 — Design review iteration 3 of the amended design: triage (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner).

**Review:** `PASSED` on the design at `2d425f3`: 0 blockers, 13 majors, 30 nits (REV-101 to REV-143). ReviewDispatch: `batch; peak 4/4; eligible 7; delivery`; seven lenses answered, the operability lens was omitted by the fast pass for a module. This is the third and last review of this design (the cap of three iterations).

**Dispositions.** 40 accepted, 8 of them in a modified form; 3 left to the build. None rejected. The design editor confirmed every batch, and its closing audit of the design against the report ended with status SUCCESS.

| Finding | Disposition | What changes |
| :--- | :--- | :--- |
| REV-101 | Accepted | The design records that the Poland clause left G-4 for `ai_play_quality`; the test author removes the test. |
| REV-102 | Accepted (modified) | The lint gate is the workspace without `--all-features` plus `standard_ai` and the harness with all features; the `scenario_schema` fault is reported, not fixed here. |
| REV-103, REV-105, REV-143 | Accepted | §3.1 names the brief (notes on this cut, registration of `ai_play_quality`, path of the cut's design) and the hand-over file as documents of the cut; the brief is corrected at finalization. |
| REV-104 | Accepted | Version 1 is the AI source at the commit that finalizes this cut; the rule to raise the number starts after it. |
| REV-106 | Accepted | The 30-minute budget of the full-game test is restored. |
| REV-107 | Accepted (modified) | The account of one game uses the tool's round digests and, for who held which victory hex, the gym's record of the same game. |
| REV-108 | Accepted | Reports, plans, summaries and errors of a power turn are private to the acting side in a live match; recorded for `wasm_bridge`. |
| REV-109 | Accepted | Third seam limit: the budget rules hold behind the seam only on the current Stage 2 validation view. |
| REV-110 | Accepted (modified) | A planner error must not leave the seam as a failed policy; recorded as a requirement on `wasm_bridge`, whose design owns the how. |
| REV-111 | Accepted | Caller rule after an error: keep the applied steps, try `end_turn` once, else restore a checkpoint. |
| REV-112 | Accepted | G-7 gains a worst-turn limit on `wasm32` (10 s) and measures median and worst over a whole game; the call belongs in a worker. The limit was set before the measurement, from what a player would take for a hang. Refined after the measurement only in wording: a game can end before round 150, so the goal says "a whole game". |
| REV-113, REV-114, REV-118, REV-122 to REV-128, REV-130, REV-131 | Accepted | Wording brought in line with the code and with earlier decisions (I checked each claim against the code). |
| REV-115 | Accepted (modified) | A proposed version is identified by its source content, a number is unique only among accepted versions; the rest belongs to `ai_play_quality`. |
| REV-116, REV-117 | Accepted (REV-116 modified) | The harness records the AI version beside the 3-round hash and one test asserts they agree. No stronger check. |
| REV-119 | Accepted | Hand-off note to the owner of `turn_engine`: `run_match` is a Tier 2 caller on `wasm32` too. |
| REV-121 | Accepted | Every pair of figures in the tool's text output is labelled with its side; the tool and its tests change. |
| REV-134 | Accepted (modified) | Repetition is cut, but the limit "functions, is not worth playing" stays in the purpose, the non-goals and the deferred options, because the owner requires it to be visible (DEC-M2-122). |
| REV-135 to REV-142 | Accepted | Formatting and wording. |
| REV-120 | Accepted (modified) | No contract change; the hand-off notes tell `wasm_bridge` to pass each directive exactly as `plan_theater_directives` returned it. |
| REV-129, REV-132, REV-133 | Left to the build | No design change; the build names the diff base, keeps rule 3 in words, and serializes a summary from a power-turn report for the consumer check. |

**Consequences for the build:** tests change through the test author (removal of `poland_capitulates_early`, labelled text lines, the recorded AI version); the tool's text report changes; one more measurement (a whole game on `wasm32` under Node).

## DEC-M2-147 — Tests follow the fourth amendment; test audit iteration 4 (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner).

**What was done.** The test lock was opened and the test author changed three test files (commit `652a631`): the test `poland_capitulates_early` and its constant were removed with the goal clause (DEC-M2-145, REV-101); a harness test asserts that `AI_VERSION` equals the version recorded beside the three-round hash (REV-116, REV-117); the tool's text tests check that every figure stands behind the name of its side (REV-121). I checked the diff: no other assertion was weakened, and the new assertions failed against the code as it was.

**Audit.** Iteration 4, delta-scoped with `AmendedRequirements: G-4`, on revision `652a631`: `APPROVED`, 0 blockers, 1 major, 2 nits. ReviewDispatch: `batch; peak 4/4; eligible 4`. Report committed as `ab3a126`.

| Finding | Disposition | Reason |
| :--- | :--- | :--- |
| TEST-045 (major): the closing line's victories were compared as a set, so a tool that credited them to the wrong side would pass | Accepted | A real gap, closed with one assertion per side in the existing test. |
| TEST-046 (nit): a digest line with scores and attack counts exchanged would pass | Accepted | §2.2.6 lists the scores before the attack counts; comparing in line order is simpler than sorting. |
| TEST-047 (nit): the label check accepts only the spelling of the example line | Rejected | The example line of §2.2.6 is the form, and the tool follows it. No test change was asked for. |

The test author made the two fixes (commit `4a7ddab`); I checked the diff again. By the build procedure a fix after an approving audit needs no second audit. The lock was sealed again over 38 files, digest `c544…ea31`.

**Production change that followed.** `text_report.rs` prints each pair of figures behind the names of the sides, and the recorded AI version is 1.

## DEC-M2-148 — Verification and practical check of the functional AI; Confirmation 2 (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner). Decision: proceed to the code review of the cut.

**Checks, all run by me on 2027-01-01 on Linux x86_64, all with exit code 0:** `cargo fmt --all -- --check`; the test lock (38 files intact); `cargo test --workspace --no-fail-fast` (1,515 tests); `cargo test -p standard_ai --features cli` (186); `cargo clippy --workspace --all-targets -- -D warnings`; `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -- -D warnings`; `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings`; `cargo build --target wasm32-unknown-unknown -p standard_ai`; `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` (the three-round hash and the recorded version pass on `wasm32`); `cargo run -p xtask -- check`; `cargo test --release -p europe_atlantic_harness --test ai_full_game` (6 of 6 in 433 s; budget 30 minutes); `cargo test -p ai_gym` (315).

**Changed paths since the base `4c3e7b7`** lie in `crates/standard_ai`, `crates/europe_atlantic_harness`, the documents of §3.1, and the two pieces of work that ride on the branch (`ai_gym`; the capitulation correction). No earlier rule crate and nothing under `packages/` changed (INV-10).

**Cost (G-7, G-8), measured by me with the tool:** eight recorded seeds, native release: median power turn 0.12 to 0.16 s, worst 0.44 to 0.85 s with one worker and up to 1.31 s with four, one game 103 to 160 s on one thread; the batch takes 1,310 s with one worker and 383 s with four (0.29), with byte-equal output. Other programs ran on the machine, so these are upper estimates.

**Measured by a worker agent, not by me:** `wasm32` under Node over the whole game of seed 1939 (590 power turns): median 0.23 s, worst 1.16 s, final hash equal to the native one; and the standing-order summaries of 36 power turns accepted by the TypeScript validator. The scratch programs are not in the repository.

**Practical check of the tool as an operator:** text and `json` output, replay check, timings, the packed archive and the directory as input, two unseen seeds, eight kinds of bad input. One thing was unclear and was changed (figures now stand behind their side). Two were left and written into the hand-off notes: timings are in microseconds, and the tool and the gym date an event at a round change one round apart.

**One game was read** (seed 1939) and its account and the faults of play are in `docs/openspec/specs/standard_ai/handoff_notes.md`. The game is legal and repeatable and is not believable as a war; that is the stated limit of this cut.

**Not verified:** any platform other than Linux x86_64; a browser; a human opponent.

## DEC-M2-149 — Code critic iteration 1 over the whole cut: triage (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner).

**Review.** `APPROVED` on revision `c0f0023`: 0 blockers, 9 majors, 14 nits (CODE-001 to CODE-023). ReviewDispatch: `batch; peak 4/4; eligible 5; delivery`. The general lens reported that its context was compacted, so no file earned a clean full-audit mark. Report committed as `97c2801`.

| Finding | Disposition | Reason and change |
| :--- | :--- | :--- |
| CODE-001 (major): a unit far from a capture target can be sent straight at it and stall where the land route needs a detour | Deferred to `ai_play_quality` | It is a fault of play, traced and not seen in a game, and its fix changes a decision of version 1. That would move the recorded hash and make the measured games and the account of the read game stale. Decisions change in the cut that judges each change by a tournament. Written into the hand-off notes as a fault of play, and reported to the owner. |
| CODE-002 (major): no test would notice `apply_action` refusing one of the turn player's actions | Accepted | The test engine records such refusals and one existing test asserts that there are none. Tests only. |
| CODE-003 (major): the handling of a failure in the middle of a game has no test | Accepted (modified) | One test, if the existing failing fixture can be moved to the second power with a small change; the test author reports back if the engine does not fail there. The header comment that calls this unreachable is corrected either way. |
| CODE-004 (major): `ReplayMismatch` and `WorkerFailed` have no test | Accepted | Two small in-module tests. This replaces the earlier decision to leave them untested (TEST-007), because they need no seam. |
| CODE-005 (major): exit code 1 for output that cannot be written | Accepted | One test. |
| CODE-006 (major): the two planner `EngineFault` cases | Accepted | One two-row test; `wasm_bridge` must handle these errors. |
| CODE-007 (major): garrison that cannot entrench; convoy duty on arrival | Accepted | One check each. |
| CODE-008, CODE-009, CODE-017 | Accepted | The doc comments name the error for a view that does not fit the scenario. |
| CODE-010 | Accepted | The tool checks that a path which is no directory is a regular file before it opens it. |
| CODE-011 | Accepted | Path advice only when the path cannot be read; otherwise the message says to correct the pack. |
| CODE-012 | Accepted | A comment at each place says why the lookup cannot fail. |
| CODE-013 | Accepted | An unknown unit type in the queue is an `EngineFault` like everywhere else. |
| CODE-014 | Accepted | One direct test of `failed_before_start`. |
| CODE-015, CODE-018, CODE-019, CODE-020, CODE-022, CODE-023 | Accepted | Cleanups without a change of behaviour. |
| CODE-016 | Accepted | The design sentence of §2.3.2 gains the word "threatened"; the code is the decision of version 1 and stays. |
| CODE-021 | Deferred | The shared place for the helper is a rule crate this cut may not change. |

**What the test author found.** All seven checks were added and pass, so none of them found a defect (commit `cd91c0a`). A failure in the middle of a game is reachable without a seam: the fixture of the overflowing economy now takes the power, and with the second power the engine breaks when the first power's turn ends. The two tests inside the crate share one test-only module that loads the repository's pack; the design's verification plan now says so (commit `1f0a7f1`, with the wording change of CODE-016).

## DEC-M2-150 — Test audit iteration 5 over the tests added after the code review: triage (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner).

**Why an audit.** The additions changed a shared fixture and the test engine, so the build's rule for a fixture change applied and the changed test files were audited again, in delta mode.

**Audit.** `APPROVED` on revision `cd91c0a`: 0 blockers, 2 majors, 3 nits (TEST-048 to TEST-052). ReviewDispatch: `batch; peak 4/4; eligible 4; delivery (results returned grouped, no peak shortfall)`. No compacted reviewer. Report committed as `de7ae27`. The auditors did not audit the two tests inside the crate, which are outside the listed test files; I read them myself.

| Finding | Disposition | Change |
| :--- | :--- | :--- |
| TEST-048 (major): the record of a game that never started is checked in three values only | Accepted | The whole record is compared with one assertion. |
| TEST-049 (major): no test checks that the tool's line for a failed game names round and power | Accepted | One test on the game that fails in the middle. |
| TEST-050 (nit): a failed game's replay result | Accepted | The same game is played with the replay check asked for, and the result must be absent. |
| TEST-051 (nit): four assertions written twice | Accepted | One shared helper. |
| TEST-052 (nit): a fixture comment leaves out a fact | Accepted | One sentence. |

**What was done.** The test author made the five changes (commit `e46564a`); 194 crate tests pass. I read the diff: every change adds or strengthens a check and none is weakened. The tests were sealed again (39 files, digest `5a3c9d35...460b8a`). No further audit round: the audit approved, and the fixes are the ones it named.

## DEC-M2-151 — Code review repairs checked; Confirmation 3 (`standard_ai`)

**Elephant decision, never human approval** (delegated by the owner).

**Repairs made by me** (production code, one commit): CODE-008, 009, 010, 011, 012, 013, 015, 017, 018, 019, 020, 022 and 023 as decided in DEC-M2-149. CODE-016 is the design wording of commit `1f0a7f1`. CODE-001 is written into the hand-off notes as fault of play 11.

**My own check of the diff.** I read the whole diff of the repairs against the decisions. Twelve of the thirteen change no behaviour. One does: with CODE-013 an item of an unknown unit type in the production queue is an engine fault, where the code used to skip it. That had no test, so the test author added one row to the table of views that do not fit their scenario (commit `76e7f6b`). I ran that test on the code before the repair, where it fails in the new row, and on the repaired code, where it passes. The tests were sealed again (39 files, digest `076636bb...376ea2cc`).

**Tried as an operator.** The two new messages for a scenario path: a named pipe, `/dev/null` and a missing path give the advice to name a directory or an archive; a pack with a wrong `schema_version` and a file that is no archive say `correct the pack`. All five end with exit code 2, and the named pipe no longer makes the tool wait. A game on the real pack still runs.

**Checks on the final state, run by me on 2027-01-01, all with exit code 0:**

| Check | Result |
| :--- | :--- |
| `cargo fmt --all -- --check` | clean |
| Test lock | 39 files intact |
| `cargo test -p standard_ai --features cli --no-fail-fast` | 194 passed |
| `cargo test --workspace --no-fail-fast` | 1,521 passed, 0 failed |
| `cargo test -p ai_gym --no-fail-fast` | 315 passed |
| `cargo clippy --workspace --all-targets -- -D warnings` | clean |
| `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -- -D warnings` | clean |
| `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings` and the `wasm32` build | clean |
| `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` | 5 passed, among them the recorded three-round hash |
| `cargo run -p xtask -- check` | up to date |
| `cargo test --release -p europe_atlantic_harness --test ai_full_game` | 6 passed in 416 s |

The recorded three-round hash is unchanged, natively and on `wasm32`, so no repair changed a decision of version 1. The cost figures of DEC-M2-148 were not measured again, because no repair touches the path of a turn.

**Confirmation 3.** The code review had no blocker, so the swarm does not run again. Decision: proceed to finalization.

## DEC-M2-153 — Machine 1's review of `standard_ai`: triage and the one bounded revision (Elephant decisions)

* Review note `docs/openspec/peer-notes/m1-review-of-standard_ai.md` (Machine 1, on Windows, of commit `07c8511`): approved; 0 blockers, 0 majors, 2 medium, 4 low. Machine 1 confirmed on Windows, natively and on `wasm32`, the three-round hash that this machine recorded on Linux. Every decision below is an Elephant decision under the owner's standing approval, never human approval.
* ACCEPTED, finding 1 (medium): the strategic planner turned the number of items that a capacity pays for into a `usize` before it applied the limit of the production queue. For a capacity of 2^32 × 50 or more the planner failed with `IntegerOverflow` on `wasm32` and planned the turn natively, against INV-9. The limit is now applied before the conversion, and the conversion cannot fail. No decision changes for any capacity that fitted before, so `AI_VERSION` stays 1 and the recorded hash is unchanged. The case is not only theoretical inside the tests: the fixture `overflowing_economy` gives the other power the highest capacity the engine allows. One test, `a_capacity_for_more_items_than_32_bits_count_is_planned` in `tests/wasm_parity.rs`, compiled for both targets; the test author showed it failing on `wasm32` against the old code.
* ACCEPTED, finding 2 (medium): the merge follows the order that both review notes name. One documented merge brings Cut 13, Cut 18, the capitulation correction of the pack (`eb0e575`) and the `serde_json` lock update (`48c1e47`).
* DEFERRED to `ai_play_quality`, finding 3 (low): the AI reads the whole map twice in each power turn. A refactor of the situation reading is not a bounded repair. The saving has not been measured. Written into `docs/openspec/specs/ai_play_quality/scope_from_standard_ai.md` §10 and told to the owner.
* ACCEPTED, finding 4 (low): design §2.2.8 and hand-off note 5 said that the budget rules hold once the bridge passes the current Stage 2 validation view. They do not fully: the view does not tell what was spent earlier in the turn, so the shares are shares of the remaining capacity and a second research investment can follow one already made. Both texts say so now.
* NOT CLOSED, finding 5 (low, informational): no event of the pack can bring the United Kingdom, the Soviet Union, the United States or Finland to its capitulation threshold, so the Axis can win on victory points only. The reviewer accepts this for version 1. The Elephant does not decide it: it is a question of what game the owner wants, so it is written into the scope of `ai_play_quality` as an open question and reported to the owner.
* DEFERRED to `ai_play_quality`, finding 6 (low): the choice of the theatre for new units does not count what the same turn queues. Changing it would change the decisions of version 1. Written into the scope document.
* Who did what: the Elephant made the production and document changes; one test author (`sdd-egm-red-implementer`, Opus) wrote the test and showed it red on `wasm32` before the repair.
* Checks run by the Elephant on Linux x86_64 after the repair, all exit 0: `cargo fmt --all -- --check`; `cargo test -p standard_ai --features cli --no-fail-fast` (195 passed); `cargo test --target wasm32-unknown-unknown -p standard_ai -p europe_atlantic_harness` (6 passed, the recorded three-round hash unchanged); `cargo test -p europe_atlantic_harness --test ai_hash_parity` natively; `cargo clippy -p standard_ai -p europe_atlantic_harness --all-targets --all-features -- -D warnings`; `cargo clippy --target wasm32-unknown-unknown -p standard_ai -- -D warnings`. Design lint: links 0, structure 0. The full set of checks (whole workspace, `xtask check`, the release games) is run on the merged result and recorded with the merge.
