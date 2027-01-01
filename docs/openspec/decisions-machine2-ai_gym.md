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
