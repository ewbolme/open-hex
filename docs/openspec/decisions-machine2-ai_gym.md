# Machine 2 decision ledger — Cut 18 `ai_gym`

Decisions here are Elephant decisions under the owner's standing delegation, never human approval, unless an entry says the owner said so. Blind reviewers do not read this file.

## DEC-M2-124 — Design of `ai_gym` drafted and promoted

**Owner's direction (2027-01-01):** the gym is worth a subsystem cut of its own; the other machine should be able to submit AI version candidates without interfering with this machine.

**Elephant decisions at the design gates:**
1. Mode: ad-hoc roadmap cut, slug `ai_gym`, archetype `module` (a library and a command-line tool). The cut block is not appended to `docs/openspec/architecture_brief.md` on this branch, because the standing rule forbids editing that file on feature branches; the new cut is reported to the owner.
2. Phase 1 questions answered by the Elephant:
   * How two versions meet in one game: a referee process and one seat process per version, speaking JSON lines (chosen over linking two copies of the crate under different names, which needs a rename step per version and breaks on shared type names, and over comparing self-play results only, which cannot say who is stronger).
   * How a seat is built: the entry's `crates/standard_ai` laid over the gym's own baseline commit in a detached working copy under the work directory, so every entry of a run shares the rule crates, and a candidate is a branch that changes one directory.
   * Who owns the milestones: the pack's owner (the Standard AI's design and the harness); the gym owns the file format and the scoring.
   * No external boundary to probe: `git` and `cargo` are the repository's own tools. Eval scope: none (deterministic cut).
3. Stages 1 to 3 approved and the draft promoted to `docs/openspec/specs/ai_gym/design.md`; structure and link checks exit 0.
4. Branch `cut-18-ai-gym` off `cut-13-standard-ai` at `974c1b5`. The gym is built and pushed before AI version 2, so that Machine 1 can work on candidates.

## DEC-M2-125 — The roadmap file is edited on this branch, by the owner's permission

**Owner's words (2027-01-01):** "I am here - you can edit the architecture brief" and "put your notes form each cut into it".

**Done:** `docs/openspec/architecture_brief.md` gets the `ai_gym` cut block in Section 5, its node and edges in the Section 3 diagram, its row in the crate table, and a new Section 6 with Machine 2's notes for Cuts 10, 13, 17 and 18 (hand-off notes, drawbacks accepted in design that harm play, needs in other cuts, the Elephant failings of DEC-M2-122, the hold on Cuts 14 to 16). This sets aside, for this edit only, the standing rule against editing that file on a feature branch. The "Applies to" lists of CINV-1, CINV-2 and CINV-4 in Section 1 are left as they are, to keep the merge with Machine 1's edits small; Section 6 says so. The workspace status script still reads Section 5 (18 cuts).

## DEC-M2-126 — Triage of design review round 1 (59 findings)

**Review:** blocked; 4 blockers, 37 majors, 18 nits by the report's rows (its summary table says 35 and 20); seven of eight lenses (operability is skipped for a `module` cut); peak four reviewers.

**Elephant dispositions:**
* **Accepted, 53 (REV-001 to REV-046 and REV-053 to REV-059, with REV-002, REV-010, REV-013 and REV-028 modified):**
  * The four blockers are all real and all accepted: the record holds starting holders and totals (REV-001); the referee reads the world before the strategic stage, after the seat's steps and after `end_turn`, and credits what `end_turn` decides to the turn just ended (REV-003, REV-004); the idle-unit event is replaced by figures the referee can read itself (REV-002).
  * No graded figure comes from the AI being judged (REV-005, REV-006): land contact, idle units, losses (REV-007) and supported attacks (REV-009, REV-010) are defined in the gym's design from the referee's world. This changes G-11, G-12, C-3, C-4 and C-5 of the `standard_ai` design, which are reworded in that design's next amendment.
  * A seat gets a restricted engine that refuses queries for the other side (REV-014). Accepted although the authors are trusted, because a candidate that reads the enemy's view by mistake would make "stronger" false without any sign.
  * The builder reads the repository with `git archive` and registers nothing (REV-016), lays over only `crates/standard_ai/src` (REV-020), builds under a lock with its own target directory (REV-031).
  * REV-013 modified: no identity is compiled into programs. The builder writes an identity file, the record holds the commits, and the design claims only what the state-hash comparison gives: a rule difference ends the game as invalid at the first turn at which it changes the game.
  * REV-028 modified: a failed turn still forfeits; its code and steps are kept in the record.
* **Left to the build, 4 (REV-047 to REV-050):** argument hygiene for `git`, one private step type, reuse of existing helpers, cleanup of the build directory.
* **Rejected, 2 (REV-051, REV-052):** the roadmap file was edited while the review ran and now registers the cut and states the order of work.

**Needs in other cuts from this triage:** the `turn_engine` design must name the gym's referee as a permitted native-only caller of `TurnEngine::world()` (REV-017; Machine 1's design, reported, not edited).

**No drawback was accepted that takes something away from a user of the gym.** Where a finding offered a cheaper alternative that would have weakened a promise (narrowing INV-4 instead of restricting the engine; amending INV-3 to allow self-reported grades), the stronger fix was chosen.

## DEC-M2-127 — Remediation of round 1 closed; follow-ups; second review round

* Three `MUTATE` batches and the `FINALIZE` pass were acknowledged; the closing summary reports `SUCCESS`. All 59 findings have a disposition (53 accepted, 4 of them modified; 4 left to the build; 2 rejected). Link and structure checks of the design exit 0.
* Elephant follow-ups decided while the batches ran, each appended to its finding's resolution: a hex handed over by a capitulation is never "lost undefended"; a unit carried at sea is never rear-idle; the support check counts only wings above a ground-attack threshold set in the milestone file; the two values used during play are stored in the record and a mismatch at scoring is refused; a fresh compile of `standard_ai` for every seat and separate build directories per baseline commit; the time-limit invariant covers process seats only; incomplete games enter no tally; a failed record write exits 1.
* Accepted from the closing audit: a `stop` operation on `Seat`; `--milestones` on `play` gives the history score per game, and the competence checks appear in `score` and in tournament self-play.
* The design changed materially, so a second review round follows (the cap is three).
* **Owner's instruction (2027-01-01):** "pause after the goldfish review and wait for the 5 hour tokens to refresh". After the second round comes back, no build step starts before the 5-hour limit resets at 12:00 UTC.

## DEC-M2-129 — Second review round: passed; triage waits for the usage limit

* Round 2 verdict `PASSED`: 0 blockers, 17 majors, 25 nits (REV-060 to REV-101), seven lenses, peak four reviewers, no relitigation.
* By the owner's instruction the Elephant pauses here until the 5-hour usage limit resets at 12:00 UTC on 2027-01-01. Nothing of round 2 is triaged yet.
* After the reset: triage REV-060 to REV-101 (Elephant decisions; the majors are mostly missing definitions in the record and the scoring rules, and are expected to be accepted), one remediation pass through the design remediator with `FINALIZE`, link and structure checks, commit; no third swarm unless the remediation changes a contract materially; then `/sdd-egm:build ai_gym`.

## DEC-M2-131 — Triage of review round 2 (Elephant decisions, never human approval)

The usage limit reset at 12:00 UTC on 2027-01-01 (5-hour limit at 0% used) and work resumed.

* **Accepted as written or with the wording below: all 17 majors and 20 nits of Tables 1 and 4** (REV-060 to REV-090, REV-096 to REV-101). None asks for a new component; they are missing definitions and unstated outcomes.
* **Left to the build (`DEFERRED_TO_IMPLEMENTATION`): REV-091 to REV-095.**
* **Rejected: none.**

Choices made where the finding left one open:

1. REV-060: the report and error items the adapter reads join the Standard AI's stable entry point (an amendment of that design, listed in §2.7). The diagnostics are kept; version 1 already has them.
2. REV-061: a side of `play_game` is a seat or a start fault; an absent commit is `null` in JSON and the word `unknown` only in text.
3. REV-063: a round holds a row only for a power that played in it; measures read only rows that exist.
4. REV-064: "at war" is the engine's `can_attack_or_raid` against at least one nation, which is the Standard AI's meaning.
5. REV-067: entrenching does not count as employing a unit.
6. REV-068: the score peak is the first round that reached the side's highest total.
7. REV-069: at a round limit the "never" kinds are judged on the rounds played and `victor` is not met; in a game that did not finish they are not met.
8. REV-070: once the engine has a victor, no seat fault changes the outcome.
9. REV-072: the referee never waits on a seat's streams after the deadline; the process group is ended on Unix only, and the hand-off notes say what that leaves on other systems.
10. REV-073: `--candidate` limits a tournament to the new version's games; 40 games for three entries within 75 minutes.
11. REV-079: record files are separated with `+`.
12. REV-085: the gym keeps `ten_round_loss` without a precondition, and C-1 is listed among the Standard AI's amendments.
13. REV-089: the cut delivers a draft milestone file for H-1 to H-12 in its own document folder; the `standard_ai` cut moves it into the harness.

No third swarm is planned: the remediation defines terms and outcomes and adds one option (`--candidate`), one helper (`resolve_baseline`) and result types, none of which changes the architecture that two rounds have reviewed. The structure and link checks run after it.

## DEC-M2-132 — Remediation of round 2 closed; design ready for the build (Elephant decisions)

* Three remediation batches acknowledged and `FINALIZE` returned `Status: SUCCESS`. Link and structure checks exit 0. All 42 findings of round 2 have a disposition: 37 accepted, 5 left to the build, none rejected.
* **Follow-up decisions taken when the remediation workers asked:**
  1. A victory or a round-limit stop inside a `side_regains` window is judged on the rounds played, like `score_peaks`; so is `capitulates` at a round limit.
  2. `resolve_baseline` returns the checked-out commit and whether the rule crates are clean. A run always has a baseline commit; only building a seat needs a clean tree. Records and tables carry `baseline_clean` and the output says when it is false.
  3. On Unix the process group of a seat is ended with the system `kill` program (no new crate). A seat exits with code 0 when its input ends.
  4. `ScoreResult` carries the final round and totals.
  5. A game that forfeits before any step carries the values read at engine creation as its final values; only a game whose engine could not be created has none, and its header has no starting totals and no victory hexes.
  6. A fault `code` is a short identifier; anything else is recorded as `Other` with the seat's text in the message.
* **Left as they are, noted for the build:** `play` prints the run's header as `tournament` does. Uncommitted changes under `crates/standard_ai/src` do not make the baseline unclean: trying an uncommitted AI as the `self` entry against committed versions is the intended use, and the `self` seat carries no entry commit.
* **For the Standard AI's design (amendment part 2):** the stable-entry items, G-11, G-12, C-1, C-3, C-4 and C-5 are to be reworded as §2.7 of the gym design lists; the 5 per cent limit of C-4 needs another look because entrenched rear garrisons now count as idle.
* **Roadmap file:** the gym's entry now names the error of a failed turn among the calls into `standard_ai` and the candidate tournament (covered by the owner's permission of 2027-01-01 for this cut's entry and notes).
* **No third swarm.** The cap is three; two rounds ran. The changes of this round add definitions, outcomes, one option and result types to an architecture both rounds reviewed, so the build proceeds. Elephant decision, never human approval.

## DEC-M2-133 — Build of `ai_gym` started (Elephant decisions)

* `/sdd-egm:build ai_gym` invoked on branch `cut-18-ai-gym`; `CutBase` is `5d5e4d3`.
* **Own lock file.** The build's test lock is `.test_lock_ai_gym.json`, with lock arguments `--test-dir crates --test-glob 'ai_gym/tests/*.rs' --test-glob 'ai_gym/tests/common/*.rs'`. The skill's step "clear stale locks" is not applied to `.test_lock.json`, because that file is the live lock of the unfinished `standard_ai` build on the same working tree.
* **Red phase.** One Red worker (Opus, high effort) wrote 235 tests in 29 files with 14 helper files, and stubs for the crate. Verified by the Elephant: `cargo fmt --all -- --check` exit 0; `cargo test -p ai_gym --no-fail-fast` compiles, 0 passed, 235 failed. Checkpoints: stubs and wiring `88a73ec`, original Red tests `07c7756`.
* The Red worker reports that a throwaway implementation in a scratch copy passed all 235 tests in about 30 seconds and that about 30 seeded faults were caught, all but one (which seat is told first after `end_turn`, which the design leaves open). That copy is deleted and is no part of the build.
* Names the Red worker chose where the design is open (flat `GameRecord` with `allies_`/`axis_` prefixes, `HexSide`, the row types, nations in a milestone file written as `{ kind, id }`) are accepted as the crate's interface.

## DEC-M2-134 — Test audit iteration 1: triage and one cut-local design amendment (Elephant decisions)

* Test audit of the Red tests `07c7756`: `CHANGES_REQUESTED`, 2 blockers, 23 majors, 16 nits (`ReviewDispatch: batch; peak 4/4; eligible 4; no shortfall`). Report checkpoint `docs(ai_gym): step 3 test audit report, iteration 1`.
* **Mid-build design amendment (cut-local, §2.2.1).** TEST-001 is right that no test could show a real seat handing its AI the restricted engine, because the only AI a real seat can run never oversteps. The design now names `InProcessSeat::with_player`, the same seat with the turn-playing function supplied by the caller, and says that `new` passes the Standard AI's adapter and that `ai-gym seat` serves an `InProcessSeat`. No contract of another section changes. Structure check exit 0.
* **Accepted:** TEST-001, TEST-002 (blockers); TEST-003 to TEST-013, TEST-015, TEST-017 to TEST-024 with the smallest meaningful check each; all nits (TEST-026 to TEST-039), which are cheap and sit in files that change anyway.
* **Accepted in part:** TEST-014 (the `stop` test and, through the new seam, a failing test AI on the in-process seat and on the wire; no hidden failure switch in the real binary). TEST-016 (a result that mixes complete and incomplete games; the panicking worker is rejected, because only a seam built for that one test could make a worker panic).
* **Accepted for the plan, no test:** TEST-025, TEST-040, TEST-041. The live checks follow the table of design §4.3.3 including the single-game cost comparison of G-8, and the lint, workspace and INV-7 gates are a separate step of the build.
* TEST-030: games are ordered by entry name, then seed, as §2.2.4 reads.
* TEST-020 also binds the production seat builder: it must not inherit `GIT_DIR`, `GIT_WORK_TREE` or `GIT_INDEX_FILE`.

## DEC-M2-135 — Test audit iteration 2: triage and two one-line design amendments (Elephant decisions)

* Iteration 2 on the repaired tests `ebc39e2`: `CHANGES_REQUESTED`, 2 blockers, 3 majors, 6 nits; 37 of 41 earlier findings resolved, 2 honoured as decided, 2 partial (now TEST-044, TEST-045). `ReviewDispatch: batch; peak 4/4; eligible 4; no shortfall`.
* **Cut-local design amendments** (structure check exit 0): §2.6 names the keys of the identity file (`baseline_commit`, `entry_commit`, `paths_not_applied`), which closes TEST-042 without a test change and gives a program entry with an identity file beside it a defined form; §2.2.5 says an invalid pairing is marked with the words `proves nothing`, which closes TEST-046.
* **Accepted, test repairs:** TEST-043 (blocker: one scratch repository for the three runs), TEST-044, TEST-045 (one table-driven check of margin, seed counts, incomplete games and game lines in text and Markdown), and the nits TEST-047, TEST-048, TEST-050, TEST-051, TEST-052.
* TEST-049 is for the code: the builder clears the git location variables for its own calls.

## DEC-M2-136 — Tests approved and locked; Confirmation 1 (Elephant decisions)

* Test audit iteration 3 on `88c6d47`: `APPROVED`, 0 blockers, 1 major, 5 nits (`ReviewDispatch: batch; peak 4/4; eligible 4; no shortfall`). All findings of iteration 2 are closed or deferred as decided.
* The one major (TEST-053, self-play figures unchecked in text and Markdown) and the five nits (TEST-054 to TEST-058) were fixed by the Red worker before the lock. The Elephant checked the diff: no assertion was weakened (one exit-code assertion moved into a shared helper), and `cargo test -p ai_gym --no-fail-fast` gives 0 passed, 277 failed on the stubs. Checkpoint `1024121`. No further audit round, as the build procedure allows for a repair after an approval.
* **Confirmation 1: proceed to implementation.** Elephant decision, never human approval.
* Test lock snapshot: 49 files, `LOCK_DIGEST` `c7c5f6ddef663f8946c07c8ddc5ca7a2855c998987fb37d86771ec4f43382116`, lock file `.test_lock_ai_gym.json`.
* The production code is written by one Opus worker under the Elephant's brief and is then reviewed, verified and tried on the real pack by the Elephant, who stays answerable for it.

## DEC-M2-137 — Implementation checked; choices where the design was open (Elephant decisions)

* The Opus worker's implementation of `crates/ai_gym` (about 8,200 lines in 60 files) and the draft milestone file were verified by the Elephant: test lock intact, `cargo test -p ai_gym` 277 passed, formatting, clippy (workspace, and the crate with all features), the `wasm32` build and `xtask check` exit 0. `cargo test --workspace`: 1,468 passed, 2 failed; both failures are the harness's AI hash tests, which wait on the recorded value of the unfinished `standard_ai` build and do not touch the gym. Checkpoint `a72f0d0`.
* **Three cut-local design amendments** (`fe33019`, structure check exit 0): §2.10 names the system `tar` program, which unpacks the export of `git archive`; §2.6 names the root manifests of the clean check (`Cargo.toml`, `Cargo.lock`, the toolchain file, `.cargo`); §3.1 says why the gym reads seed lists and scenario paths with its own code.
* **The copied seed-list parser and scenario loader.** The worker copied both from the Standard AI's tool, which the repository rules forbid. Sharing them through `standard_ai` is not possible: the gym is compiled against older revisions of that crate (every `rev:` entry), so it may use only the stable entry of §2.7. A shared home would be an earlier crate (`scenario_schema` for the loader), which this cut may not change. Decision: the gym keeps its own code, each file says why, and the hand-off notes ask for a public loader in `scenario_schema`.
* **Accepted choices of the worker:** percentages round down; empty `nations` or `hexes` lists are refused; a round partly played before a forfeit counts in `final_round`; an AI panic is the fault `AiError` with code `PANIC`; a seat with an identity file is refused when the run has no baseline commit; `entries` lists the entries that could play and `excluded` the others; seat and compiler text is cut at 500 characters in text and Markdown; a program path that does not exist gives `Start` forfeits; the builder recompiles `standard_ai` and `ai_gym` for every seat.

## DEC-M2-138 — Practical Verification Log and Confirmation 2 (Elephant decisions)

All five live checks of design §4.3.3 were run on the real pack with a release build (2027-01-01). Figures are in `handoff_notes.md`.

| Check | What was tried | Result |
| :--- | :--- | :--- |
| Two committed versions play (G-1) | `ai-gym tournament`, `rev:974c1b5` (version 1) against a candidate commit, seeds 1939 to 1946, draft milestone file, 32 games to round 150 | Ran to the end in 18 min 12 s with no forfeit. The table reads sensibly: the candidate won all eight seeds, margin 2,470. Only one playable commit exists on the Standard AI's branch (the one before it lacks the gym's hooks), so the second entry is a candidate commit based on it. |
| A candidate from elsewhere | The candidate was committed in a scratch clone, fetched as a branch and entered as `rev:` | Built and played; `git status` of the main working tree identical before and after. |
| Cost (G-8) | One game in process and through process seats; the 32-game and the 40-game tournament | 266 s in process (the design assumed at most 240 s), 234 s through process seats with the same final hash; 18 min 12 s (limit 60 min); 28 min 58 s (limit 75 min). |
| The record tells the war | Pictures at rounds 10, 30, 60, 100, 150 from one record's snapshots, its control changes and its milestone report | They agree (for example western Germany French by round 30, Berlin lost in round 56). |
| The output can be read | Markdown of a tournament, `ai-gym score`, and a run with an entry that does not build and a seat that never answers | Read; six unclear points are listed in the hand-off notes. No process was left behind after the forfeits. |

* A first run failed because `cargo` was not on the path; the tool said so plainly ("the program cargo cannot be run") and left the entries out.
* **Confirmation 2: proceed to the code critic.** Elephant decision, never human approval. The user asked in chat for the code review to be run.

## DEC-M2-139 — Code critic iteration 1: triage (Elephant decisions)

* Iteration 1 on the production code of `a72f0d0`: `CHANGES_REQUESTED`, 1 blocker, 9 majors, 14 nits (CODE-001 to CODE-024). `ReviewDispatch: batch; peak 4/4; eligible 5; delivery`; two lenses pruned (no prompts or model calls in the cut). All 62 production files had a clean full audit.
* **CODE-001 (blocker), accepted with a cut-local design amendment:** INV-1, INV-9 and §2.6 now give the builder's `git`, `tar` and `cargo` calls time limits (two minutes, thirty minutes) and a waiting message for the build lock. Structure check exit 0.
* **Accepted as proposed:** CODE-002 (the build directory setting), CODE-003 (final hash kept as it is read), CODE-004 (records written by rename), CODE-005 (no silent empty results), CODE-010 (one `count`), and all nits CODE-011 to CODE-024.
* **CODE-006, accepted:** `GameOutcome` refuses unknown fields; the record type's comment says that a missing optional key reads as absent.
* **CODE-007, accepted as a lock-file-only update** of `serde_json` to the newest 1.0 release (inside §3.1; the workspace requirement in the root manifest is not raised). The advisories were reported from web summaries and were not verified by the Elephant; the update is harmless either way. Machine 1 is told in the hand-off notes, because the lock file is shared.
* **Tests (policy: real gaps with the smallest meaningful check):** accepted for CODE-001 (waiting message; one deadline check), CODE-002, CODE-003 (only if an existing fixture can poison an engine after a turn), CODE-006, CODE-008 items 1 and 2 (a panicking player, a panicking seat), CODE-009 (archive scenario, seed cap, one table for the unit-use arms). **Rejected:** the test of CODE-004 (a failing write needs file-system scaffolding) and CODE-008 item 3 (a panicking worker needs a seam made only for that test; item 2 covers the same guard from the referee's side).

## DEC-M2-140 — Code critic iteration 2: approved; triage (Elephant decisions)

* Iteration 2 on the repairs up to `4543621`: `APPROVED`, 0 blockers, 2 majors, 11 nits (CODE-025 to CODE-037). All 24 findings of iteration 1 are closed as decided. `ReviewDispatch: batch; peak 4/4; eligible 5; delivery`.
* **CODE-025, accepted with a one-sentence design amendment (§2.6):** the build lock stays held while a program of the build still runs, also after the gym was interrupted. The builder's programs receive a duplicate of the lock file's handle.
* **CODE-026, accepted with a one-sentence design amendment (§2.6):** when the check for uncommitted changes cannot be made, the commit is kept, `clean` is false and the reason is printed. The header then says the baseline has uncommitted changes although that was not established; the printed reason tells the two cases apart, and a value of its own for "not checked" is not worth a change of the record format.
* **Accepted as proposed:** the nits CODE-027 to CODE-030 and CODE-032 to CODE-037.
* **CODE-031, accepted:** three small tests (a record without an optional key, a seat with a baseline commit in a run without one, an unreadable identity file), in one short pass of the Red worker. No tests are requested for CODE-025 and CODE-026: each would need a `git` or a gym process rigged only for that test.
* No blocker in this round, so the repairs are followed by the Elephant's own checks and not by a third swarm.

## DEC-M2-141 — Confirmation 3 and finalization (Elephant decisions)

* Repairs of the second code critic round are committed (`c037180`), and the three tests of CODE-031 (`d84c9e7`). No blocker was open, so the Elephant made the closing checks itself: test lock intact; `cargo test -p ai_gym` 296 passed; formatting, workspace clippy, the crate's clippy with all features, the `wasm32` build (an empty library of 2,758 bytes) and `xtask check` exit 0; `cargo test --workspace` 1,487 passed and 2 failed, both the harness's AI hash tests that wait on the unfinished `standard_ai` build; `git diff --name-only` against the cut base lists only paths of design §3.1.
* Repeated live checks after each repair round: seats built from revisions, a game through process seats equal to the same game in process (seeds 1940 and 1941, short round limits), two builds at once with the waiting message, `git status` unchanged, no process left behind. The implementation worker tried the held lock by hand (an interrupted gym, a killed gym, a stub `cargo`).
* Not covered by an automated test, by decision: the real two- and thirty-minute limits, the lock held after an interrupt (CODE-025), a failed clean check (CODE-026), a panicking worker thread, a failing record write. Not tried at all: any target other than Linux x86_64.
* **Confirmation 3: finalize.** Elephant decision, never human approval. `sdd_impl_status: VERIFIED`; all 18 deliverable rows checked, the `probe` rows on the strength of the live checks of DEC-M2-138; the brief's entry is `Completed`.
* The test lock of this cut (`.test_lock_ai_gym.json`) is released. The lock of the unfinished `standard_ai` build (`.test_lock.json`) is untouched.
* Scratch records, pictures and the stand-in clone are deleted. The two candidate branches `ai-candidate-m1-ground` and `ai-candidate-m1-economy` stay as local branches for the work on AI version 2; they are not pushed.
* Next: push `cut-18-ai-gym`, move `cut-13-standard-ai` forward to it, then the pack's capitulation fault and AI version 2, judged by the gym.

## DEC-M2-142 — `ai-gym merge` added after finalization, at the owner's request

* On 2027-01-01 the owner asked for "the merge command", so that several machines can share one tournament (the processors of one machine are the limit). The deferred option "Rebuild a tournament table from saved records" of §3.3 moves into scope: `table_from_records` (§2.2.4), `ai-gym merge` (§2.2.5), two deliverable rows and one live check (§4.3.3).
* The work is done on `cut-13-standard-ai`, which carries the gym since its finalization, as a direct task of the owner and not as a new run of the build skill: one worker writes code and tests, a code critic round reviews the diff, the Elephant verifies and tries it on the real pack.

## DEC-M2-144 — Code critic on the merge command and the capitulation fix: triage (Elephant decisions)

* Report `code_critic_report_merge_and_capitulation.md`: `APPROVED`, 0 blockers, 6 majors, 10 nits. `ReviewDispatch: batch; peak 4/4; eligible 5; delivery`; two lenses pruned (no prompts or model calls).
* ACCEPTED as written: CODE-038 (every record is checked against the thresholds before the candidate's games are chosen; one test), CODE-040 (two small tests: commits in a merged table, an entry whose seats never started), CODE-042, CODE-043, CODE-044 (entry names of records are checked), CODE-045 (saturating sums), CODE-047, CODE-048, CODE-049, CODE-050, CODE-051, CODE-052, CODE-053.
* ACCEPTED (MODIFIED): CODE-039. A plain record of 150 rounds has about 0.6 MB (57 kB measured for 15 rounds), so a tournament's records fit in memory many times over; only kept steps and map snapshots make a record large, and the table needs neither. The tool drops both from each record as it loads it. Design §2.2.5 says so. No streaming and no digests.
* ACCEPTED (MODIFIED): CODE-041. Italy is tested at the highest morale the events can give it when both events can be driven through public means, otherwise by the arithmetic of the pack's numbers; one table-driven test checks that each of the eight city events lowers the named nation's morale by its amount.
* ACCEPTED in part: CODE-046. A test for a directory named `*.json` inside a record directory; REJECTED the test of an unreadable directory (it depends on the user's rights and fails for a privileged user).
* Repairs made by one worker and checked by the Elephant: `cargo test --workspace` 1,512 passed, 2 failed (the two AI hash tests of the unfinished `standard_ai` build); `cargo test -p ai_gym` 315 passed; formatting, both clippy runs, the `wasm32` build and `xtask check` exit 0. Every new test was seen failing against a planted defect (the worker's report).
* Live check of §4.3.3 on the real pack (release build, round limit 6): two runs of one seed each, one of them with kept steps and snapshots, merged together with the records of a run over both seeds, give the table of that run apart from the entries' sources. The two deliverable rows of §4.1 are checked. No second swarm: the round had no blocker.

## DEC-M2-152 — Machine 1's review of `ai_gym`: triage and the one bounded revision (Elephant decisions)

* Review note `docs/openspec/peer-notes/m1-review-of-ai_gym.md` (Machine 1, on Windows, of commit `07c8511`): changes requested; 1 blocker, 2 majors, 1 medium, 2 low. Machine 1 ran the crate on Windows, which this machine cannot: no Windows and no Windows compile target is installed here. Every decision below is an Elephant decision under the owner's standing approval, never human approval.
* ACCEPTED, finding 1 (blocker): `ai-gym build` failed on Windows because the builder made its work directory canonical, which there gives the `\\?\` form that git refuses as the place of its archive. The builder now makes the path absolute without that form.
* ACCEPTED, finding 2 (major, 29 failing tests on Windows): the scratch directory of the tests is no longer canonical, git's global settings are read from the null device of the system, and the two expected record paths of the merge test use the system's separator. `tool_build.rs` was the one test that needed the canonical form; it now compares canonical forms on both sides and also asserts that the printed path is absolute.
* ACCEPTED IN PART, finding 3 (major, 97 tests compiled on Unix only): 38 tests now compile everywhere; 59 stay Unix-only because their fake seats are shell scripts (`process_seat_faults.rs` 17, `tournament_results.rs` 15, 24 in six other files, 3 in `seat_builder/command.rs`). DEFERRED: replacing the shell scripts by a small Rust program, which the reviewer names as the clean follow-up and not as part of this pass.
* ACCEPTED, finding 4, first part (medium): `tar` runs in the directory of the archive and gets names without a directory part, and the archive is removed whether or not the export succeeded. One test: a failed export leaves no archive.
* DEFERRED, finding 4, second and third part: ending a whole tree of programs on Windows, and holding the build lock until that tree has ended, need a Windows job object. The reviewer says this can go to a focused follow-up. It cannot be written responsibly on a machine that cannot compile or run it. The limits and what to do about them are in the gym's hand-off notes ("On Windows"), and they are reported to the owner as open, not accepted as the final state.
* ACCEPTED, finding 5 (low): after a fault that cut a power turn off, the end read overwrote the last round row's totals with the state after the cut-off steps and could take a snapshot of it, while the control changes and capitulations said nothing of those steps. Chosen: such steps show in the final totals and the final hash only; round rows, control changes, capitulations and snapshots hold what the referee's reads counted. Recording the pending changes instead was rejected: it would count half a turn as a turn, against §2.2.2 ("a turn counts as taken once the referee has made the read after the seat's steps"). Design §2.3.1 "Final values" says so now. One test.
* ACCEPTED, finding 6 (low): the flag table, the exit-code table and the output paragraph of design §2.2.5 name `merge`. The exit-code row states what the tool does: 1 when a game that the table calls for is missing or not complete.
* Who did what: the Elephant made the production and document changes; one test author (`sdd-egm-red-implementer`, Opus) made every test change and proved both new tests red against the old production code in a copy of the workspace. The Elephant read every test diff: no assertion was weakened.
* Checks run by the Elephant on Linux x86_64 on the final state, all exit 0: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace --no-fail-fast` (1,523 passed, 0 failed); `cargo test -p ai_gym --no-fail-fast` (317 passed); the `wasm32` build and tests; `cargo run -p xtask -- check`; the release run of `ai_full_game` (6 passed). Design lint: links 0, structure 0.
* Check of the un-gating without Windows, run by the test author in a copy with every test-side `unix` condition made false: clippy with `-D warnings` exit 0, the tests compile, 258 pass. This shows that nothing un-gated depends on gated code. It does not show that the tests pass on Windows.
* NOT VERIFIED: everything on Windows. The repair of the blocker follows the reviewer's own suggestion and is not run there. The owner response asks Machine 1 to run `cargo test -p ai_gym`, clippy, `ai-gym build --rev HEAD`, one game with a `rev:` entry, and the comparison of `final_state_hash` for one seed between the two systems.
