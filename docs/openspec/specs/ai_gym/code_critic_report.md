---
sdd_report_id: CCR-ai_gym
sdd_subsystem_id: ai_gym
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery (results of the first four arrived together, so the fifth waited for them)"
sdd_code_verdict: CHANGES_REQUESTED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/ai_gym/Cargo.toml
  - crates/ai_gym/src/bin/ai-gym.rs
  - crates/ai_gym/src/cli.rs
  - crates/ai_gym/src/cli/arguments.rs
  - crates/ai_gym/src/cli/entry_argument.rs
  - crates/ai_gym/src/cli/game_report.rs
  - crates/ai_gym/src/cli/play_command.rs
  - crates/ai_gym/src/cli/report.rs
  - crates/ai_gym/src/cli/score_command.rs
  - crates/ai_gym/src/cli/score_report.rs
  - crates/ai_gym/src/cli/seat_command.rs
  - crates/ai_gym/src/cli/seed_list.rs
  - crates/ai_gym/src/cli/tournament_command.rs
  - crates/ai_gym/src/cli/tournament_report.rs
  - crates/ai_gym/src/competence.rs
  - crates/ai_gym/src/competence/checks.rs
  - crates/ai_gym/src/competence/measures.rs
  - crates/ai_gym/src/contestant.rs
  - crates/ai_gym/src/entry.rs
  - crates/ai_gym/src/error.rs
  - crates/ai_gym/src/expectations.rs
  - crates/ai_gym/src/game.rs
  - crates/ai_gym/src/history.rs
  - crates/ai_gym/src/history/game_story.rs
  - crates/ai_gym/src/history/verdict.rs
  - crates/ai_gym/src/identity.rs
  - crates/ai_gym/src/in_process_seat.rs
  - crates/ai_gym/src/lib.rs
  - crates/ai_gym/src/playable_scenario.rs
  - crates/ai_gym/src/process_seat.rs
  - crates/ai_gym/src/process_seat/process.rs
  - crates/ai_gym/src/protocol.rs
  - crates/ai_gym/src/record.rs
  - crates/ai_gym/src/referee.rs
  - crates/ai_gym/src/referee/air_support.rs
  - crates/ai_gym/src/referee/allegiance.rs
  - crates/ai_gym/src/referee/position.rs
  - crates/ai_gym/src/referee/record_keeper.rs
  - crates/ai_gym/src/referee/seats.rs
  - crates/ai_gym/src/referee/snapshot.rs
  - crates/ai_gym/src/referee/turn_effects.rs
  - crates/ai_gym/src/referee/victory_hexes.rs
  - crates/ai_gym/src/restricted_engine.rs
  - crates/ai_gym/src/results.rs
  - crates/ai_gym/src/run.rs
  - crates/ai_gym/src/seat.rs
  - crates/ai_gym/src/seat_builder.rs
  - crates/ai_gym/src/seat_builder/command.rs
  - crates/ai_gym/src/seat_builder/compile.rs
  - crates/ai_gym/src/seat_builder/repository.rs
  - crates/ai_gym/src/seat_server.rs
  - crates/ai_gym/src/sides.rs
  - crates/ai_gym/src/standard_ai_adapter.rs
  - crates/ai_gym/src/standard_error.rs
  - crates/ai_gym/src/step_form.rs
  - crates/ai_gym/src/tournament.rs
  - crates/ai_gym/src/tournament/pairing.rs
  - crates/ai_gym/src/tournament/schedule.rs
  - crates/ai_gym/src/tournament/self_play.rs
  - crates/ai_gym/src/tournament/table.rs
  - crates/ai_gym/src/wording.rs
  - crates/ai_gym/src/worker_pool.rs
iteration: 1
---

# Code Critic Report: `ai_gym`, Iteration 1

## 1. Executive Summary

**Verdict: CHANGES_REQUESTED.** 1 Blocker, 9 Major, 14 Nit. Status is OK: no reviewer dropped out.

The one Blocker is that the seat builder and baseline resolution run `git`, `tar` and `cargo` with no time limit (CODE-001). The reviewer who raised it says it is unlikely in normal use, and fixing it runs into the wording of design invariant INV-1 (see "Conflicts to Decide" below).

The Majors that bear on the trustworthiness of results are CODE-002 (a configured Cargo build directory can put another baseline's rule crates into a seat) and CODE-003 (an engine failure leaves the record without its final state hash).

* **Scope**: first full audit of 62 production files, all new in this cut. The review was static; no reviewer ran code. The figure of 277 passing tests comes from the caller.
* **Reviewers**: authenticity, runtime resilience, general, security and contract/readability. The authenticity, general and security reviewers were requested with model `opus` and effort `medium`; the host reported no substitution.
* **Pruned lenses**: `agentic_security` and `prompt_governance`. `🟢 FAST_PASS: No prompts or GenAI SDK integrations detected` (design declares `Eval Scope: None` and no target file is a prompt or skill blueprint).
* **Findings by origin**: all 24 come from this first round. There are no `[EARLIER-ROUND MISS]` or `[PRE-EXISTING]` items.
* **Compaction**: `CompactedAgents`: none. `UnknownCompactionAgents`: none. `CleanFullAuditedFiles`: all 62 target files (listed in the frontmatter).
* **ReviewDispatch**: `batch; peak 4/4; eligible 5; delivery (results of the first four arrived together, so the fifth waited for them)`.

### Conflicts to Decide

1. **CODE-001 against INV-1.** The design says "The gym reads the clock only for the seat time limit and for timings printed to standard error." A deadline on build subprocesses needs the clock for a third purpose. INV-9 bounds seat exchanges only, and the design names no build time limit. Fixing the finding therefore needs a design amendment; the alternative is a `REJECTED` or `DEFERRED` disposition with a rationale.
2. **CODE-007 against §3.1 and INV-7.** Raising the `serde_json` requirement in the root `Cargo.toml` changes more than the member lines this cut may change there. Updating only `Cargo.lock` stays inside §3.1, although it affects every crate.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-001 | 🔴 Blocker | runtime_resilience | `seat_builder/command.rs:44-49` | Git, tar, cargo and the build lock wait without limit |
| CODE-002 | 🟡 Major | general | `seat_builder/compile.rs:62-72` | Cargo build-dir setting can share rule crates across baselines |
| CODE-003 | 🟡 Major | general | `referee/record_keeper.rs:216-221` | Engine failure during play leaves the final state hash null |
| CODE-004 | 🟡 Major | runtime_resilience | `run.rs:248-255` | Record written in place can destroy the earlier good record |
| CODE-005 | 🟡 Major | runtime_resilience / authenticity | `cli/report.rs:42-43`, `tournament.rs:140-142` | Serialization and check refusals silently become empty results |
| CODE-006 | 🟡 Major | authenticity | `record.rs:78-100` | Strict record reader accepts unknown and missing fields |
| CODE-007 | 🟡 Major | security | `Cargo.toml:21` | Locked serde_json version falls in three published advisories |
| CODE-008 | 🟡 Major | authenticity | `run.rs:177-183`, `referee.rs:95-100` | No test reaches the three panic-recovery branches |
| CODE-009 | 🟡 Major | authenticity | `playable_scenario.rs:59-79` | Archive scenarios, seed cap and some action arms are untested |
| CODE-010 | 🟡 Major | contract_readability | `competence/measures.rs:19-22` | The count helper is copied into three modules |
| CODE-011 | 🟢 Nit | security | `entry.rs:86-88` | Off-pattern revision names can be built and played |
| CODE-012 | 🟢 Nit | security | `referee/seats.rs:166-174` | Missing run baseline is compared as the string "unknown" |
| CODE-013 | 🟢 Nit | security | `contestant.rs:120` | Unreadable identity file skips the baseline check silently |
| CODE-014 | 🟢 Nit | security | `process_seat/process.rs:163-164` | Seat standard error passes control characters to the terminal |
| CODE-015 | 🟢 Nit | runtime_resilience | `run.rs:77-100` | Failed baseline resolution is dropped without a message |
| CODE-016 | 🟢 Nit | authenticity / runtime_resilience | `referee.rs:63-102`, `run.rs:142-168` | Panic guards do not cover all the promised calls |
| CODE-017 | 🟢 Nit | contract_readability | `cli/game_report.rs:1`, `cli/score_report.rs:1` | Shared report parts live in single-command report files |
| CODE-018 | 🟢 Nit | contract_readability | `cli/score_command.rs:52-88` | Record scoring is implemented inside the command module |
| CODE-019 | 🟢 Nit | contract_readability | `cli/report.rs:153` | No-value marker is one constant and two literals |
| CODE-020 | 🟢 Nit | contract_readability | `history/game_story.rs:23-29` | `is_broken_off` restates the negation of `is_complete` |
| CODE-021 | 🟢 Nit | contract_readability | `cli/score_report.rs:21-35` | Failed land-contact check reads as value "none" |
| CODE-022 | 🟢 Nit | contract_readability | `competence/checks.rs:111-122` | Names `without` and `with` do not say rounds |
| CODE-023 | 🟢 Nit | contract_readability | `competence/measures.rs:120-121` | A capacity pair is named `turn` |
| CODE-024 | 🟢 Nit | contract_readability | `expectations.rs:253-255` | Generic parameter `Entry` reuses the contestant term |

Paths in the tables are under `crates/ai_gym/src/`, except `Cargo.toml`, which is `crates/ai_gym/Cargo.toml`.

### [🔴 Blocker] CODE-001: Build and git subprocesses can hang a run forever

* **Location**: `crates/ai_gym/src/seat_builder/command.rs:44-49` (`run`); also `crates/ai_gym/src/seat_builder.rs:173` (`Workshop::open`) and `crates/ai_gym/src/process_seat/process.rs:181-188` (`end_group`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  pub(super) fn run(command: &mut Command) -> Result<Output, GymError> {
      command.output().map_err(|error| {
  ```
* **What's Wrong**:
  1. Every `git`, `tar`, `cargo clean` and `cargo build` call goes through `output()`, which waits without limit.
  2. `Run::prepare` calls `resolve_baseline` on every `play` and `tournament`, even with only `self` entries. A stalled `git` (for example on an unresponsive filesystem, or a `git` stub on `PATH` that sleeps) hangs the run before any game, with no message.
  3. `cargo build` waits on Cargo's package-cache lock when another process holds it. Its standard error is captured, so the user sees nothing.
  4. `lock.lock()` on `build.lock` (`seat_builder.rs:173`) also waits silently, so one hung build hangs every later run on that work directory.
  5. `end_group` calls `kill` with `status()`, also unbounded, on the teardown path after a passed seat deadline. A stall there is very unlikely.
* **Severity note**: The reviewer rated this Blocker because the lens treats a missing timeout on blocking subprocess input or output as one. It also states that likelihood in normal use is low (standard input is null, no command fetches) and that the severity may reasonably be weighed lower. The rating is within the role ceiling, so it is kept.
* **How to Fix**:
  1. Run these programs through one helper with a deadline: spawn, drain the pipes on threads, poll `try_wait`, and kill the process group when the deadline passes. Use a short bound for `git` and `tar` and a generous one for `cargo`.
  2. Call `try_lock` first and report "waiting for another build" before blocking.
  3. Amend INV-1 in the design to allow the clock read (see "Conflicts to Decide").
* **Tests to Add**: A subprocess that outlives its deadline ends with `SeatBuild`. A build that finds the lock taken says that it is waiting.

### [🟡 Major] CODE-002: A configured Cargo build directory can mix rule crates between baselines

* **Location**: `crates/ai_gym/src/seat_builder/compile.rs:62-72` (`cargo`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  .env("CARGO_TERM_COLOR", "never")
  // The seat has to run on this machine.
  .env_remove("CARGO_BUILD_TARGET")
  .args([command_name, "--release", "--locked", "--target-dir"])
  .arg(target_dir);
  ```
* **What's Wrong**:
  1. With `CARGO_BUILD_BUILD_DIR` set, or `build.build-dir` in the user's Cargo configuration, `--target-dir` moves only the final artifacts. Intermediate output of every baseline goes to one shared directory. The pinned toolchain is 1.100.1, and Cargo has had this setting since 1.91.
  2. Workspace crates have the same identity in both exports, and exported files carry their commit's time. After a build on baseline A, Cargo can treat A's rule crates as fresh while building baseline B. `forget_compiled_ai` cleans only `standard_ai` and `ai_gym`.
  3. B's seat would then contain A's rule crates while its identity file names B, and it would be reused from then on. Design §2.6 step 4 requires the explicit target directory "whatever the environment says" and that compiled output is never shared between baselines.
  4. Confidence: the missing override is certain from the code. The reuse of stale crates is inferred from Cargo's rules and was not reproduced.
* **How to Fix**: In `cargo()`, also set `.env("CARGO_BUILD_BUILD_DIR", target_dir)`. The environment variable takes precedence over configuration files, so this covers both inputs for `clean` and `build`.
* **Tests to Add**: A case with `CARGO_BUILD_BUILD_DIR` set, beside the existing `CARGO_TARGET_DIR` case in `tests/tool_build.rs`.

### [🟡 Major] CODE-003: An engine failure during play erases the final state hash

* **Location**: `crates/ai_gym/src/referee/record_keeper.rs:216-221` (`RecordKeeper::finish`)
* **Contributing Lenses**: `general`
* **Verbatim Evidence**:
  ```rust
  self.read_totals(engine);
  if let Ok(world) = engine.world() {
      self.record.final_state_hash = Some(engine.state_hash().to_hex());
      // In the round in which the game ends, its end is the end of the round.
      self.add_snapshot(world, options);
  }
  ```
* **What's Wrong**:
  1. A game plays some turns, then `TurnEngine::end_turn` fails inside its closure (for example an integer overflow in phase A or B), or an applied action fails after its first write. Either one poisons the engine.
  2. `engine.world()` then returns `SessionPoisoned`, the branch is skipped, and the record holds `null`, because this is the only place that sets `final_state_hash`.
  3. Design §2.3.1 ("Final values") requires the last hash the referee could read, absent only when the engine could not be created. The record loses the last verified state of a game that someone needs to diagnose.
* **How to Fix**: Store the hash as it is read: in `read_start`, and wherever the referee computes it for `compare_hash` and `tell_seats`. Let `finish` overwrite it only while the engine is sound.
* **Tests to Add**: An engine poisoned after at least one completed turn still gives a record with a final state hash.

### [🟡 Major] CODE-004: A failed record write destroys the older record

* **Location**: `crates/ai_gym/src/run.rs:248-255` (`write_record`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  let text = serde_json::to_string(record).map_err(|error| format!("{file_name}: {error}"))?;
  fs::write(record_dir.join(&file_name), text).map_err(|error| format!("{file_name}: {error}"))
  ```
* **What's Wrong**:
  1. `fs::write` truncates the target and then writes. A full disk or an interrupted run leaves a partial `<allies>+<axis>+<seed>.json` in place of a good record from an earlier run. An interrupted process reports nothing.
  2. Design §3.3 expects the records of an interrupted run to be scored with `ai-gym score`, and one truncated file makes that command exit 2 and score none of the files named with it.
* **How to Fix**: Write to a sibling temporary file and `rename` it onto the final name, as `Workshop::publish` does for the identity file. Remove the temporary file on error.
* **Tests to Add**: A write that fails leaves the earlier record file unchanged.

### [🟡 Major] CODE-005: Errors that "cannot happen" would be reported as success

* **Location**: `crates/ai_gym/src/cli/report.rs:42-43` (`render`); `crates/ai_gym/src/tournament.rs:140-142` (`FinishedGame::new`)
* **Contributing Lenses**: `runtime_resilience / authenticity`
* **Verbatim Evidence**:
  ```rust
  // The results hold only strings, numbers and lists of them, which JSON can always express.
  OutputFormat::Json => serde_json::to_string(result).unwrap_or_default() + "\n",
  ```
* **What's Wrong**:
  1. If serialization failed, `--format json` would print an empty line and could still exit 0.
  2. `check_competence(...).unwrap_or_default()` would turn a refused record into "0 checks, 0 failed".
  3. Neither path is reachable with today's types and options; both become false successes if a later change breaks that assumption. The runtime reviewer rated this Major and the authenticity reviewer Nit; the higher rating applies.
* **How to Fix**:
  1. Make `render` return a `Result`, and exit 1 with a message on failure.
  2. Have `FinishedGame::new` report the refusal on standard error or carry it into the table.

### [🟡 Major] CODE-006: The strict record reader is not strict

* **Location**: `crates/ai_gym/src/record.rs:78-100` (`GameOutcome`), used by `load_record` at lines 263-275
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  /// How a game ended.
  #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
  pub enum GameOutcome {
  ```
* **What's Wrong**:
  1. Design §2.2.3 says a record is "parsed strictly". Every record struct denies unknown fields, but `GameOutcome` does not, so `"outcome":{"Victory":{"side":"allies","note":"x"}}` loads.
  2. Derived `Option` fields default to `None` when the key is missing. A file without `baseline_commit` or `final_state_hash` loads as if the value were `null`, although the record type documents absence as `null`.
  3. `record_file.rs` tests unknown fields only at the top level and in a round row, and a missing field only for the non-optional `final_round`.
* **How to Fix**:
  1. Add `#[serde(deny_unknown_fields)]` to `GameOutcome`.
  2. Either require the optional keys, or state in the doc comment that a missing key reads as absent.
* **Tests to Add**: An unknown field inside `outcome` is refused. A record with a missing optional key behaves as documented.

### [🟡 Major] CODE-007: Locked `serde_json` 1.0.154 is in the range of three advisories

* **Location**: `crates/ai_gym/Cargo.toml:21` (`serde_json`), resolved by the root `Cargo.toml:13` and `Cargo.lock:665-666`
* **Contributing Lenses**: `security`
* **Verbatim Evidence**:
  ```toml
  serde_json = { workspace = true }
  ```
* **What's Wrong**:
  1. The security reviewer reports three advisories issued in December 2026. It read them through web page summaries; `cargo audit` was not available, and they were not checked a second time.

     | Advisory | Defect | Patched in |
     | :--- | :--- | :--- |
     | [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650) | Crafted input parsed into `Value` bypasses the nesting limit and overflows the stack | 1.0.157 |
     | [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html) | `RawValue` deserialized from a `Map` skips validation | 1.0.157 |
     | [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659) | Undefined behavior when JSON text is read directly into a map with `bool` keys | 1.0.156 |

  2. No vulnerable path was found in use, so this is not a Blocker. The gym's four parse sites (`protocol.rs:155`, `record.rs:274`, `identity.rs:39`, `compile.rs:46`) target typed structs. No `RawValue` was found in `ai_gym` or its five workspace dependencies, `Value` appears only in test code, and the only `bool`-keyed map is in a unit test with fixed input.
* **How to Fix**: Move the lockfile to `serde_json` 1.0.157 or later and run `cargo audit`. Raising the workspace requirement as well affects every crate and goes beyond §3.1 (see "Conflicts to Decide").

### [🟡 Major] CODE-008: No test reaches any of the three panic-recovery branches

* **Location**: `crates/ai_gym/src/run.rs:177-183` (`Run::play_guarded`); `crates/ai_gym/src/referee.rs:95-100` (`play`); `crates/ai_gym/src/in_process_seat.rs:90-91` (`InProcessSeat::play_restricted`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let reported = catch_unwind(AssertUnwindSafe(|| (self.player)(&mut restricted)))
      .unwrap_or_else(|_| Err(panic_fault()));
  ```
* **What's Wrong**:
  1. The design promises that "`play_game` never panics" (§2.2.2) and that "a worker that panics gives only its game `EngineFailure`" (§2.2.4).
  2. No test makes a player or a seat panic. The `PANIC` code, the `AiError` mapping, the `EngineFailure` outcome and the survival of the other games are unverified.
* **How to Fix**: Add the tests below in new files, because the existing test files are locked. `Run::play_guarded` is private, so it needs a unit test beside it.
* **Tests to Add**:
  1. An `InProcessSeat::with_player` whose player panics gives `Forfeit`, `AiError`, code `PANIC`.
  2. A test `Seat` that panics in `play_power_turn` gives `EngineFailure`, with both seats stopped once.
  3. A worker panic in a run costs only its own game.

### [🟡 Major] CODE-009: Documented input and measurement branches have no test

* **Location**: `crates/ai_gym/src/playable_scenario.rs:59-79` (`read_scenario`, `load_archive`); `crates/ai_gym/src/cli/seed_list.rs:60-65` (`parse_seed_list`); `crates/ai_gym/src/referee/turn_effects.rs:172-188` (`used_unit`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  } else {
      load_archive(path)?.bundle
  };
  ```
* **What's Wrong**:
  1. The help text of `--scenario` offers an `.openhex` archive, and no test loads one.
  2. The 4,096-game limit (`TooManyGames`), which stops a huge seed range from being expanded, is never triggered.
  3. The `used_unit` arms for `ReassignCommand`, `RefitEntity`, `DisembarkGroundUnit` and `AmphibiousAssault` are not exercised. The embarked case does not prove the `EmbarkGroundUnit` arm either, because a unit at sea is never idle. A mistake here would distort `rear_idle_ground_units`, which feeds two competence checks.
* **How to Fix**: Add the tests below in new files.
* **Tests to Add**:
  1. Pack the small test war as an archive and play it.
  2. Refuse a seed list such as `0..18446744073709551615`.
  3. Table rows for reassigned, refitted and disembarked units that end on land, far from the enemy.

### [🟡 Major] CODE-010: The same `count` helper is copied into three modules

* **Location**: `crates/ai_gym/src/competence/measures.rs:19-22`, `crates/ai_gym/src/referee/position.rs:40-43`, `crates/ai_gym/src/tournament.rs:209-212` (`count`); written inline again at `crates/ai_gym/src/history.rs:47-48`
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  fn count(items: impl Iterator) -> u32 {
      u32::try_from(items.count()).unwrap_or(u32::MAX)
  }
  ```
* **What's Wrong**: The repository rule is "Never copy a helper". The function is identical in three modules, and `score_history` writes the same saturating conversion twice more. A change to the width or overflow policy of record counts would have to be made in each place.
* **How to Fix**: Keep one `pub(crate)` `count` in a small shared module and use it from all four places.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-011 | `entry.rs:86-88` (`has_usable_name`); sink `run.rs:249-254` | The exemption for written revision names does not check that resolution failed. `rev:origin/x=rev:origin/x` is built and played, against §2.2.5; its record writes would probably all fail. No practical path traversal was found. | Exempt only an entry whose revision did not resolve, or refuse the name in `Run::prepare` after the build. |
| CODE-012 | `referee/seats.rs:166-174` (`check_description`) | With no run baseline, an identity file naming `"unknown"` passes the check. Nothing is gained by it, since a program without an identity file is accepted anyway. | Match on the `Option`, return `Mismatch` for `None`, and use "unknown" only in the message. |
| CODE-013 | `contestant.rs:120` (`SeatProgram::find`) | `Path::exists` is false for a dangling symlink or any metadata error, so the baseline check (INV-5) is skipped silently. Scenario and state hashes still apply. | Use `symlink_metadata`, treat only `NotFound` as absent, and let `SeatIdentity::load` report other problems. |
| CODE-014 | `process_seat/process.rs:163-164` (`pass_diagnostics`) | Only trailing whitespace is trimmed, so a carriage return or ANSI escape from a seat can overwrite the entry-name prefix or imitate gym progress lines. | Replace control characters other than tab before calling `report`. |
| CODE-015 | `run.rs:77-100` (`Run::prepare`) | A failed baseline resolution is discarded. With only `self` and program entries the run shows "baseline unknown", built program seats forfeit with `Mismatch`, and the cause is never printed. | Report the error on standard error when resolution fails. |
| CODE-016 | `referee.rs:63`, `95-102` (`play`); `run.rs:142-168` (`play_and_report`) | `describe`, `stop`, engine creation and `finish` are outside `catch_unwind`, as are scoring, the progress line and the record write. No input that panics there was found; a caller's own `Seat` could. The general reviewer observed the same and did not raise it. | Guard the whole per-game body, or narrow the "never panics" wording. |
| CODE-017 | `cli/game_report.rs:1`, `cli/score_report.rs:1` | Each file holds one command's report plus parts that other reports import. | Move the shared header, table, forfeit, record-file and check-wording functions to one shared file. |
| CODE-018 | `cli/score_command.rs:52-88` (`score_file`) | Scenario refusal, checks, history score and `ScoreResult` assembly sit in the command handler. | Move the construction of a `ScoreResult` from a loaded record next to `results.rs`. |
| CODE-019 | `cli/report.rs:153`, `cli/score_report.rs:83`, `cli/game_report.rs:13` (`NO_VALUE`) | Column alignment depends on a literal `"-"` matching `NO_VALUE`; changing the constant would break it silently. | Define `NO_VALUE` in `report.rs` and use it in all three places. |
| CODE-020 | `history/game_story.rs:23-29` (`is_broken_off`) | Which outcomes count as a finished game is decided here and again in `record.rs:104`. | Return `!record.outcome.is_complete()`. |
| CODE-021 | `cli/score_report.rs:21-35` (`failed_check_words`) | A failed check reads `germany, land_contact none, limit 12`, which can be taken as "not measured" when contact never followed. | Say in plain words that the event never happened. |
| CODE-022 | `competence/checks.rs:111`, `122` (`check_land_contact`) | `without` and `with` hold round numbers but do not say so. | Rename to `first_round_without` and `first_round_with`. |
| CODE-023 | `competence/measures.rs:120-121` (`unspent_capacity`) | An `(unspent, available)` tuple is named `turn`, which in this file means a `Turn`, and is read through `.0` and `.1`. | Destructure it into named parts. |
| CODE-024 | `expectations.rs:253-255` (`check_each`) | The generic parameter `Entry` reuses the project term for a contestant, but stands for a nation or hex. | Rename to `Item`, with `items`. |

## 3. Recommended Action Plan

1. **Decide CODE-001.** Either amend INV-1 and add bounded subprocess runs with a "waiting for another build" message, or record a `REJECTED` or `DEFERRED` disposition with a rationale.
2. **Fix what affects the trustworthiness of results**: CODE-002 (build directory), CODE-003 (final state hash), CODE-004 (atomic record write).
3. **Tighten error handling and parsing**: CODE-005 and CODE-006.
4. **Update the dependency**: CODE-007, with a lockfile update that stays inside §3.1.
5. **Add the missing tests in new files**: CODE-008 and CODE-009.
6. **Remove the duplication**: CODE-010, then take the Nits (CODE-011 to CODE-024) as time allows.
