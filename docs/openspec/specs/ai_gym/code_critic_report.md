---
sdd_report_id: CCR-ai_gym
sdd_subsystem_id: ai_gym
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery (the first four reviewers returned together, so the fifth waited for them)"
sdd_code_verdict: APPROVED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/ai_gym/src/child_program.rs
  - crates/ai_gym/src/cli/play_report.rs
  - crates/ai_gym/src/cli/report_parts.rs
  - crates/ai_gym/src/cli/score_command.rs
  - crates/ai_gym/src/cli/score_report.rs
  - crates/ai_gym/src/cli/tournament_command.rs
  - crates/ai_gym/src/count.rs
  - crates/ai_gym/src/entry.rs
  - crates/ai_gym/src/panic_guard.rs
  - crates/ai_gym/src/referee/seats.rs
  - crates/ai_gym/src/results.rs
  - crates/ai_gym/src/run.rs
  - crates/ai_gym/src/seat_builder/command.rs
  - crates/ai_gym/src/seat_builder/compile.rs
  - crates/ai_gym/src/seat_builder/repository.rs
  - crates/ai_gym/src/whole_file.rs
iteration: 2
---

# Code Critic Report: `ai_gym`, Iteration 2

## 1. Executive Summary

**Verdict: APPROVED.** 0 Blockers, 2 Majors, 11 Nits. Status is OK: no reviewer dropped out. Only Blockers block the verdict, so the two Majors are still open work.

All 24 findings of iteration 1 are resolved as their dispositions say. The two rejected test requests (parts of CODE-004 and CODE-008) are honoured.

The two Majors:

* **CODE-025** is a side effect of the CODE-001 repair. The builder's programs now lead their own process groups, so Ctrl-C ends the gym but not `cargo`, `git` or `tar`. The build lock is released while they may still run.
* **CODE-026** `[EARLIER-ROUND MISS]`: a failed `git status` throws away a baseline commit that was already resolved, against design §2.2.1 and INV-5.

Round facts:

* **Scope**: repair re-audit of the 38 production files modified or new in the repair, 16 read in full and 22 by their changes. The review was static; no reviewer ran the gym, its tests or clippy. The figure of 293 passing tests comes from the caller.
* **Reviewers**: authenticity, runtime resilience, general, security and contract/readability. The authenticity, general and security reviewers were requested with model `opus` and effort `medium`; the host reported no substitution.
* **Pruned lenses**: `agentic_security` and `prompt_governance`. `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected`.
* **Findings by origin**: 12 active findings come from the repair; 1 is an `[EARLIER-ROUND MISS]` (CODE-026). There are no `[PRE-EXISTING]` items.
* **Test changes**: the authenticity reviewer found only added tests and helpers apart from import lines, with no assertion removed, weakened or skipped.
* **To check**: CODE-036 names a closure that clippy may reject. If it does, the `-D warnings` gate of design §4.3.1 fails. This was not verified.
* **Compaction**: `CompactedAgents`: none. `UnknownCompactionAgents`: none. `CleanFullAuditedFiles`: the 16 files read in full (listed in the frontmatter).
* **ReviewDispatch**: `batch; peak 4/4; eligible 5; delivery (the first four reviewers returned together, so the fifth waited for them)`.

### Conflicts to Decide

1. **CODE-026 against the output wording of §2.2.5.** The proposed fix returns `clean: false` when the state of the tree could not be checked. The design has no value for "not checked": `baseline_clean` is absent only when there is no baseline commit, and a tournament header prints "baseline has uncommitted changes" beside a false one. Either accept that wording for an unchecked baseline, or amend the design. (This point is the synthesizer's; the general reviewer mentioned only the refusal text of `build_seat`.)

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-025 | 🟡 Major | authenticity / general / runtime_resilience / security | `child_program.rs:38-51` | Interrupted gym leaves builder programs running outside the build lock |
| CODE-026 | 🟡 Major | general | `seat_builder.rs:53-59` | Failed `git status` discards the resolved baseline commit |
| CODE-027 | 🟢 Nit | security | `run.rs:86-88` | Any git failure exempts a revision's name from the check |
| CODE-028 | 🟢 Nit | authenticity / security | `child_program.rs:62-73,119-123` | Process group may be killed after its leader was reaped |
| CODE-029 | 🟢 Nit | runtime_resilience | `run.rs:164-167` | Panic in scoring can leave `repeatable: false` on engine failure |
| CODE-030 | 🟢 Nit | runtime_resilience | `referee/seats.rs:114-119` | Message for a panic in `describe` names no side |
| CODE-031 | 🟢 Nit | authenticity | `record.rs:73-74` | Three small behaviours of the repair have no test |
| CODE-032 | 🟢 Nit | contract_readability | `seat_builder/repository.rs:12-13` | `EXPORT_TIME_LIMIT` also limits calls that export nothing |
| CODE-033 | 🟢 Nit | contract_readability | `seat_builder.rs:154-155` | `take_turn` uses the game's word "turn" for a lock |
| CODE-034 | 🟢 Nit | contract_readability | `seat_builder.rs:48-53,79-89` | Public builder docs omit time limits and the lock wait |
| CODE-035 | 🟢 Nit | contract_readability | `child_program.rs:133-136` | `start_thread` does not document its error |
| CODE-036 | 🟢 Nit | contract_readability | `tournament.rs:85-87` | Closure around `FinishedGame::new` is redundant |
| CODE-037 | 🟢 Nit | contract_readability | `run.rs:194-201` | "Checks were not run" message does not identify the game |

Paths in the tables are under `crates/ai_gym/src/`.

### Prior-Finding Closure

Iteration 1 ended `CHANGES_REQUESTED` with 1 Blocker, 9 Major and 14 Nit findings.

| Prior ID | Disposition | Status | Evidence |
| :--- | :--- | :--- | :--- |
| CODE-001 (Blocker): builder programs and lock wait without limit | ACCEPTED, design amended | RESOLVED | `child_program.rs:38-110`; `seat_builder/compile.rs:13,39,61-65`; every call in `seat_builder/repository.rs`; waiting line `seat_builder.rs:155-167`; tests in `seat_builder/command.rs:75-136` and `tests/tool_build_lock.rs`. Side effect filed as CODE-025. |
| CODE-002 (Major): Cargo build directory shared across baselines | ACCEPTED | RESOLVED | `seat_builder/compile.rs:75-76`; test `build_directory_of_the_environment_is_not_used` |
| CODE-003 (Major): engine failure leaves final state hash null | ACCEPTED | RESOLVED | `referee/record_keeper.rs:116,122-124,217-224`; `referee.rs:266,276-280,302`; `tests/engine_failures.rs:44-56` |
| CODE-004 (Major): record written in place | Fix ACCEPTED; failing-write test REJECTED (honoured) | RESOLVED | `whole_file.rs:13-24`; `run.rs:293-299` |
| CODE-005 (Major): refusals become empty results | ACCEPTED, no test | RESOLVED | `cli/report.rs:43-53`; `cli.rs:110-118`; `run.rs:194-203`; `tournament.rs:127-144` |
| CODE-006 (Major): record reader not strict | ACCEPTED (MODIFIED) | RESOLVED | `record.rs:13-14,73,81`; test `unknown_field_in_the_outcome_is_refused`. The missing-key half has no test (CODE-031). |
| CODE-007 (Major): vulnerable `serde_json` | ACCEPTED (MODIFIED): lock file only | RESOLVED | `Cargo.lock:665-666` has 1.0.158; root `Cargo.toml:13` still says 1.0.154, as required |
| CODE-008 (Major): panic branches untested | ACCEPTED (MODIFIED); worker-thread test REJECTED (honoured) | RESOLVED | `tests/engine_failures.rs:81-93` (panicking seat); `tests/in_process_seat.rs:153-155` (panicking player) |
| CODE-009 (Major): input and measurement branches untested | ACCEPTED | RESOLVED | Tests `archive_is_played_like_its_directory`, `endless_seed_range_is_refused`, `unit_used_by_any_order_is_not_idle` (four arms, `tests/record_position.rs:275`) |
| CODE-010 (Major): `count` helper copied | ACCEPTED | RESOLVED | `count.rs:4-6` is the only definition |
| CODE-011 (Nit): off-pattern revision names | ACCEPTED | RESOLVED | `entry.rs:76-99`; `cli/entry_argument.rs:26-28`; test `resolved_revision_may_not_be_named_as_written`. A remaining edge is CODE-027. |
| CODE-012 (Nit): missing baseline compared as "unknown" | ACCEPTED | RESOLVED | `referee/seats.rs:183-189` |
| CODE-013 (Nit): unreadable identity file skips check | ACCEPTED | RESOLVED | `contestant.rs:121,135-138` |
| CODE-014 (Nit): control characters from seats | ACCEPTED | RESOLVED | `process_seat/process.rs:148,154-159` |
| CODE-015 (Nit): baseline failure dropped silently | ACCEPTED | RESOLVED | `run.rs:93-95` |
| CODE-016 (Nit): panic guards incomplete | ACCEPTED, no tests | RESOLVED | `referee.rs:87-91,96`; `referee/seats.rs:55,148`; `run.rs:164,217,293` |
| CODE-017 (Nit): shared report parts misplaced | ACCEPTED | RESOLVED | `cli/report_parts.rs` and `cli/play_report.rs`; no `game_report` reference remains |
| CODE-018 (Nit): scoring inside command module | ACCEPTED | RESOLVED | `results.rs:51-96`; `cli/score_command.rs:35-48` |
| CODE-019 (Nit): no-value marker literals | ACCEPTED | RESOLVED | `cli/report.rs:8,160`; `cli/score_report.rs:56`; `cli/report_parts.rs:56,71,130` |
| CODE-020 (Nit): `is_broken_off` restates `is_complete` | ACCEPTED | RESOLVED | `history/game_story.rs:24-26` |
| CODE-021 (Nit): failed land-contact check reads "none" | ACCEPTED | RESOLVED | `cli/report_parts.rs:120-132`; test `land_contact_that_never_came_is_told_in_plain_words` |
| CODE-022 (Nit): names do not say rounds | ACCEPTED | RESOLVED | `competence/checks.rs:111-113,124-126` |
| CODE-023 (Nit): capacity pair named `turn` | ACCEPTED | RESOLVED | `competence/measures.rs:116-124` |
| CODE-024 (Nit): generic parameter `Entry` | ACCEPTED | RESOLVED | `expectations.rs:253-262` |

### [🟡 Major] CODE-025: An interrupted gym leaves the builder's programs running outside the build lock

* **Location**: `crates/ai_gym/src/child_program.rs:38-51` (`run_within`), reached from `crates/ai_gym/src/seat_builder/command.rs:46-51` (`run`)
* **Contributing Lenses**: `authenticity / general / runtime_resilience / security` (three rated it Major, security rated it Nit)
* **Verbatim Evidence**:
  ```rust
  command.stdout(Stdio::piped()).stderr(Stdio::piped());
  lead_own_group(command);
  let mut child = command.spawn()?;
  let finished = finish_within(&mut child, start, time_limit);
  ```
* **What's Wrong**:
  1. The CODE-001 repair introduced this. Before it, `git`, `tar` and `cargo` ran through `command.output()` in the gym's own process group, so Ctrl-C ended them with the gym. Now each leads its own group, the crate handles no signals, and an interrupt ends only the gym.
  2. The time limit dies with the gym. A silent, hung `cargo` or `rustc`, which is the case CODE-001 was about, can then stay indefinitely and keep Cargo's target lock, so later builds on that baseline wait until their own limit passes.
  3. The system releases `build.lock` with the gym. The next build takes it without a waiting line and may empty and re-export directories that the orphan still uses. This breaks §2.6, "Builds run one at a time under a lock file".
  4. How far it goes is not established. A busy `cargo` may stop at its next write to the closed pipe, after its running `rustc` jobs finish. The authenticity reviewer thinks a wrong seat is plausible (the orphan finishes the old `standard_ai` after the new build's `cargo clean`); the general reviewer found no sequence that certainly produces one. Nobody reproduced either.
  5. The design does not excuse it: INV-9 leaves interrupted runs out of its own promise only, and the accepted limit of §2.5 covers seats, not builder programs.
* **How to Fix**:
  1. Keep the group kill at the limit, which CODE-001 needs, and make the lock live as long as the builder's programs. One way without a new crate is to give each builder program a duplicate of the locked file handle, for example as its standard input (`Stdio::from(lock.try_clone()?)`) in place of `Stdio::null()`.
  2. Check that the programs really inherit the handle. A long-lived daemon started by `cargo` must not keep it, or the lock would stay held.
  3. The alternative is to accept surviving builder programs and name that limit in the design.
* **Tests to Add**: Kill an `ai-gym` that is building and show that a second build waits for the surviving program.

### [🟡 Major] CODE-026: `[EARLIER-ROUND MISS]` A failed `git status` discards the resolved baseline commit

* **Location**: `crates/ai_gym/src/seat_builder.rs:53-59` (`resolve_baseline`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  Ok(Baseline {
      commit: repository.resolve("HEAD")?,
      clean: repository.is_clean()?,
  })
  ```
* **What's Wrong**:
  1. `HEAD` can resolve while `git status` fails: a damaged index file does this, and since the repair so does a status scan that passes the two-minute limit. `is_clean()?` then fails the whole call.
  2. The run continues with no baseline commit. Records and the table carry `baseline_commit: null`, every `rev:` entry is left out, and every seat program with an identity file forfeits all its games as `Mismatch`, even one built on the checked-out commit.
  3. §2.2.1 says `resolve_baseline` "fails only when the repository has no checked-out commit", and INV-5 says a run has a baseline commit whenever the repository has one.
* **How to Fix**:
  1. Resolve the commit first. When `is_clean` fails, report its error on standard error and return the commit with `clean: false`.
  2. `build_seat` then still refuses to build, which keeps §2.6's `SeatBuild` for a passed limit. Adjust its refusal text (`seat_builder.rs:93-96`), which would otherwise claim uncommitted changes that were never established. See "Conflicts to Decide" for the table header.
* **Tests to Add**: A repository with a damaged index still gives a baseline with its commit.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-027 | `run.rs:86-88` (`Run::prepare`), `entry.rs:82-90` (`check_names`) | `is_ok()` reads a timeout or a passing git failure as "does not resolve". If the later build resolves it, a name such as `rev:origin/ai-v2` plays unchecked and reaches the record's file name, where `/` separates paths. The text is the operator's own. | Apply `check_name` again to every entry that `Contestant::prepare` returns successfully. |
| CODE-028 | `child_program.rs:62-73,119-123` (`finish_within`, `end_with_children`) | The leader may be reaped before the group is killed. If the process holding a pipe left the group, the number can be reused and the kill can hit an unrelated group. This needs PID reuse. The comment claims a guarantee that this path lacks. | Wait for both streams before reaping the leader, under the same deadline, or at least correct the comment. |
| CODE-029 | `run.rs:164-167` (`Run::play_and_report`) | The recovery path replaces only `outcome`, so a `Timeout`, `Exited` or `Start` record keeps `repeatable: false` while it reads as an engine failure. No way to trigger the panic was found. | Set `repeatable: true` with the replaced outcome. |
| CODE-030 | `referee/seats.rs:114-119` (`Seats::check`) | "a seat panicked while it described itself" does not say which side. Only a library caller's own `Seat` can reach it. | Put `side` into the message. |
| CODE-031 | `record.rs:73-74` (`GameRecord::steps`), `referee/seats.rs:186` (`check_description`), `contestant.rs:135-138` (`is_there`) | No test covers a record without an optional key, a seat with a baseline commit in a run without one, or a broken or unreadable identity file. | Add one case each in new tests: both keys read as absent, `Mismatch` with "unknown", and a `Start` forfeit. |
| CODE-032 | `seat_builder/repository.rs:12-13` (`EXPORT_TIME_LIMIT`) | The constant also limits `rev-parse`, `status` and `diff-tree`. | Rename to `GIT_AND_TAR_TIME_LIMIT`. |
| CODE-033 | `seat_builder.rs:154-155` (`take_turn`) | "Turn" means a game turn in this crate, and the name does not mention the lock. | Rename to `wait_for_build_lock`. |
| CODE-034 | `seat_builder.rs:48-53,79-89` (`resolve_baseline`, `build_seat`) | The `# Errors` sections omit the time limit, and `build_seat` does not say it can wait without limit for another build. | Document both. |
| CODE-035 | `child_program.rs:133-136` (`start_thread`) | The shared helper returns a `Result` with no `# Errors` note. | Add one line: the system cannot start the thread. |
| CODE-036 | `tournament.rs:85-87` (`run_on_scenario`) | The closure only forwards to `FinishedGame::new`. `clippy::redundant_closure` may reject it (not verified). | Pass `FinishedGame::new` directly and run the clippy commands of §4.3.1. |
| CODE-037 | `run.rs:194-201` (`Run::score`) | The message names only the seed, and a tournament plays several games per seed. Today's types cannot reach this path. | Name both entries and the seed, as the progress line does. |

### Observations (not counted)

* The security reviewer noted, without raising a finding, that `warn_of_paths_not_applied` (`seat_builder.rs:120-127`) and the "is left out" line (`run.rs:106-109`) print paths and compiler text to standard error without the control-character filter that CODE-014 added for seats. The repair did not touch these lines, and §2.11 makes naming a revision an approval to run its code.

## 3. Recommended Action Plan

1. **Fix CODE-025**: keep the build lock held while a builder program lives, or record the limit in the design.
2. **Decide the conflict, then fix CODE-026**, so that a run keeps its baseline commit when only the status check fails.
3. **Run the clippy gate** of §4.3.1 and remove the closure of CODE-036 if it is reported.
4. **Take the other Nits** (CODE-027 to CODE-035 and CODE-037) as time allows.
