---
sdd_report_id: CCR-ai_gym
sdd_subsystem_id: ai_gym
sdd_status: OK
review_dispatch: "batch; peak 4/4; eligible 5; delivery"
sdd_code_verdict: APPROVED
active_agents: [sdd-egm-code-auditor-authenticity, sdd-egm-code-auditor-runtime-resilience, sdd-egm-code-auditor-general, sdd-egm-code-auditor-security, sdd-egm-code-auditor-contract-readability]
dropped_agents: []
compacted_agents: []
unknown_compaction_agents: []
clean_full_audited_files:
  - crates/ai_gym/src/cli.rs
  - crates/ai_gym/src/cli/arguments.rs
  - crates/ai_gym/src/cli/merge_command.rs
  - crates/ai_gym/src/cli/tournament_command.rs
  - crates/ai_gym/src/cli/tournament_report.rs
  - crates/ai_gym/src/competence.rs
  - crates/ai_gym/src/error.rs
  - crates/ai_gym/src/lib.rs
  - crates/ai_gym/src/record.rs
  - crates/ai_gym/src/results.rs
  - crates/ai_gym/src/run.rs
  - crates/ai_gym/src/tournament.rs
  - crates/ai_gym/src/tournament/assembly.rs
  - crates/ai_gym/src/tournament/merge.rs
  - crates/ai_gym/src/tournament/pairing.rs
  - crates/ai_gym/src/tournament/saved_records.rs
  - crates/ai_gym/src/tournament/schedule.rs
  - crates/ai_gym/src/tournament/self_play.rs
  - crates/ai_gym/src/tournament/table.rs
  - crates/ai_gym/src/wording.rs
  - crates/europe_atlantic_harness/src/recorded.rs
  - crates/europe_atlantic_harness/src/release_lists.rs
  - scenarios/europe_atlantic/data/events.toml
  - scenarios/europe_atlantic/data/factions.toml
iteration: 1
---

# Code Critic Report: `ai-gym merge` and Europe-Atlantic Capitulation

Change set measured against commit `d0b4482`. Contracts: `docs/openspec/specs/ai_gym/design.md` for `crates/ai_gym`, and `docs/openspec/specs/europe_atlantic_scenario/design.md` for the scenario pack and its harness.

## 1. Executive Summary

**Verdict: APPROVED** (no Blocker). There are **6 Major** and **10 Nit** findings.

* One finding is wrong behavior against the design: with `--candidate`, `ai-gym merge` does not apply the threshold refusal to records of games between other entries (CODE-038).
* One is a resource risk: `merge` keeps every full record in memory (CODE-039).
* Two are test gaps on behavior the designs specify (CODE-040, CODE-041).
* Two are rule breaches in doc comments and test helpers (CODE-042, CODE-043).

All active findings are in this change set. No reviewer tagged an `[EARLIER-ROUND MISS]` or a `[PRE-EXISTING]` item.

**Pruned lenses.** `agentic_security` and `prompt_governance`: `FAST_PASS: No prompts or GenAI SDK integrations detected` (the design declares `Eval Scope: None` and no target file is a prompt or agent blueprint).

**Scope note.** At the caller's request, `contract_readability` also held the four modified test files to the repository and default rules.

**Audit status.** `CompactedAgents`: none. `UnknownCompactionAgents`: none. `CleanFullAuditedFiles`: all 24 target production files (listed in the frontmatter).

**Limits.** Reviewers had read-only tools and ran nothing. The two new recorded hashes in `crates/europe_atlantic_harness/src/recorded.rs` were not recomputed. The memory risk in CODE-039 is estimated from the types, not measured.

## 2. Findings Matrix

| ID | Severity | Contributing Lenses | Location | One-Line Summary |
| :--- | :--- | :--- | :--- | :--- |
| CODE-038 | 🟡 Major | general / authenticity | `tournament/merge.rs:80-85` (`merge_records`) | Candidate merge skips the threshold check on other games' records |
| CODE-039 | 🟡 Major | runtime_resilience | `cli/merge_command.rs:39-54` (`run`) | Merge keeps every full record in memory at once |
| CODE-040 | 🟡 Major | authenticity | `tournament/saved_records.rs:102-105` (`entry_identities`) | Merged table's commits and never-started entry have no assertion |
| CODE-041 | 🟡 Major | authenticity | `europe_atlantic_harness/tests/capitulation.rs:92-101` | Capitulation tests miss Italy's highest morale, Prague and Kiel |
| CODE-042 | 🟡 Major | contract_readability | `tournament/table.rs:25-26,47-48` | Result type docs are false for a merged table |
| CODE-043 | 🟡 Major | contract_readability | `ai_gym/tests/tool_merge.rs:71-78` | Game-line test helper body is copied into a second file |
| CODE-044 | 🟢 Nit | security | `tournament/saved_records.rs:97-102` (`entry_identities`) | Entry names read from records are not checked |
| CODE-045 | 🟢 Nit | security / runtime_resilience | `tournament/pairing.rs:85-91` (`seed_margins`) | Extreme victory totals in a record can overflow margins |
| CODE-046 | 🟢 Nit | authenticity | `cli/merge_command.rs:75-78,94-98` | Two directory-listing branches have no test |
| CODE-047 | 🟢 Nit | authenticity | `tournament/table.rs:258-265` (`is_delivered`) | Exit-code test cannot separate the two kinds of missing game |
| CODE-048 | 🟢 Nit | contract_readability | `cli/tournament_command.rs:49-61` (`print_table`) | Shared `print_table` lives inside the tournament command module |
| CODE-049 | 🟢 Nit | contract_readability | `tournament/saved_records.rs:29-32` (`refuse_record`) | The record refusal message is built in two places |
| CODE-050 | 🟢 Nit | contract_readability | `cli/merge_command.rs:24-26` | The merge `--candidate` help is hard to understand |
| CODE-051 | 🟢 Nit | contract_readability | `cli.rs:67-69` (`run`) | Exit-code doc does not mention a missing game |
| CODE-052 | 🟢 Nit | contract_readability | five files under `crates/ai_gym/src/` | Five doc-comment lines exceed the 100-column width |
| CODE-053 | 🟢 Nit | contract_readability | `capitulation.rs:1-3`, `tool_merge.rs:1` | Two new test files name no design goal |

Paths without a crate prefix are under `crates/ai_gym/src/`.

### [🟡 Major] CODE-038: A candidate merge skips the threshold check for other games
* **Location**: `crates/ai_gym/src/tournament/merge.rs:80-85` (`merge_records`)
* **Contributing Lenses**: `general / authenticity`
* **Verbatim Evidence**:
  ```rust
  let games = schedule
      .games()
      .iter()
      .filter_map(|game| recorded_games.get(game))
      .map(|saved| judge(saved, expectations))
  ```
* **What's Wrong**:
  1. The only call to `check_expected_competence` is in `judge`, which runs only for games in the candidate's schedule. Records of games between other entries are dropped first, so their thresholds are never checked.
  2. Example: entries `anvil`, `bugle` and `cello`, `--candidate bugle`, and a milestone file with `land_contact_reach = 6`. An `anvil` against `cello` record played with another value is silently accepted, and the merge exits with 0 if the other games are complete. The same input without `--candidate` is refused.
  3. Design section 2.2.4 says such records "are checked like the rest", and the doc comment of `table_from_records` says the same. The scenario, baseline, identity and duplicate checks do cover them.
* **How to Fix**: Run the threshold check over every supplied record before filtering by the schedule, next to `check_scenarios` and `common_baseline`, and report failures through `refuse_record`.
* **Tests to Add**: A candidate merge with a non-candidate record whose `land_contact_reach` differs, expecting `BadArguments` that names that record.

### [🟡 Major] CODE-039: `ai-gym merge` holds every full record in memory
* **Location**: `crates/ai_gym/src/cli/merge_command.rs:39-54` (`run`)
* **Contributing Lenses**: `runtime_resilience`
* **Verbatim Evidence**:
  ```rust
  let records = files
      .iter()
      .map(|file| load_record(file))
      .collect::<Result<Vec<_>, _>>()?;
  ```
* **What's Wrong**:
  1. Every record of every named directory is deserialized, `steps` and `snapshots` included, and kept until the table is built. The tournament path drops each record, as `tournament/assembly.rs:33` notes that a record "can be large".
  2. A snapshot holds an owner entry and an optional power string for every map hex. With `--snapshot-every` or `--keep-steps` records, merging several machines' directories could take gigabytes and get the process killed with no message. Records made without those flags are much smaller.
* **How to Fix**: Load one record at a time, reduce it to what the table needs (finished game, entry identities, baseline, path) and drop it. For duplicate detection, reload the first file only when a second record of the same game appears, or keep a content digest. `table_from_records` can keep its slice signature and share the per-record reduction.

### [🟡 Major] CODE-040: The merged table's commits and never-started entry are untested
* **Location**: `crates/ai_gym/src/tournament/saved_records.rs:102-105` (`entry_identities`); also `crates/ai_gym/src/tournament/merge.rs:90` and `:130-133` (`merge_records`, `table_entries`)
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  let known = entries.entry(name).or_insert(None);
  let Some(identity) = seat.as_ref().map(EntryIdentity::of) else {
      continue;
  };
  ```
* **What's Wrong**: Three outputs that design section 2.2.4 specifies have no assertion.
  1. Never-started entry: no test record lacks a seat, so the `continue` branch is never exercised.
  2. `entry_commit`: no successful merge has a seat with a commit, so returning `None` always would pass every test.
  3. `baseline_commit`: the parity runs use a repository without a commit, and `baseline_is_clean_only_when_it_is_in_every_record` asserts only `baseline_clean`.
* **How to Fix**: Add the two tests below. No production change is asked for.
* **Tests to Add**: Merge records with a baseline commit and seat commits and assert both in the table. Merge records where every seat of one entry is `None` (a `Start` forfeit) and assert that `ai_version` and `entry_commit` are `None` and the forfeit is counted.

### [🟡 Major] CODE-041: The capitulation tests miss Italy's highest morale, Prague and Kiel
* **Location**: `crates/europe_atlantic_harness/tests/capitulation.rs:92-101` (`italy_capitulates_when_rome_naples_and_tripoli_are_lost`); data at `scenarios/europe_atlantic/data/events.toml:328-334` and `:396-416`
* **Contributing Lenses**: `authenticity`
* **Verbatim Evidence**:
  ```rust
  occupy(&mut world, &["Suez"], "italy");
  assert_eq!(nations_that_fall(&mut world), [], "morale rises");

  occupy(&mut world, &["Tripoli", "Naples", "Rome"], "uk");
  assert_eq!(nations_that_fall(&mut world), [major("italy")]);
  ```
* **What's Wrong**:
  1. Design section 2.3.6 requires that Italy falls "even at the highest morale the events can give it". That is 7200 (6000, plus 700 for Suez, plus 500 for `stay_out_of_the_war`), but the test reaches only 6700. At 7200 the losses leave exactly the threshold of 4000, so weakening the Tripoli event from -1200 to -700 would break the contract and still pass.
  2. Section 2.3.6 names Prague and Kiel, but no test takes either city and checks German morale. A wrong hex, side or amount would go unnoticed.
  3. The shipped data is correct by the reviewers' arithmetic; the gap is in the tests.
* **How to Fix**:
  1. Raise Italy's morale by both events (resolve the decision to `stay_out_of_the_war` and take Suez) before taking the three cities.
  2. Add one table-driven test that hands over each listed city and asserts the morale change of its owner.
* **Tests to Add**: The two cases under How to Fix.

### [🟡 Major] CODE-042: Public docs of the result types are wrong for a merged table
* **Location**: `crates/ai_gym/src/tournament/table.rs:25-26,47-48` (`TournamentTable::entries`, `TournamentEntry::source`); `crates/ai_gym/src/tournament/merge.rs:25-26` (`table_from_records`)
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  /// The contestants in the order of the plan.
  pub entries: Vec<TournamentEntry>,
  ...
  /// Its source as the command line writes it.
  pub source: String,
  ```
* **What's Wrong**: `table_from_records` returns these types too, and both field docs are false for it. There is no plan and the entries are in name order, and `source` is the literal `records`, which is not a command-line source. A library caller could try to parse `source` or assume the pairing sides follow a run's order. The doc of `table_from_records` does not mention the `records` source.
* **How to Fix**: State both cases on the two fields (plan order and command-line source for a run; name order and `records` for a merged table). Add to the doc of `table_from_records` that every source reads `records` and no entry is listed as excluded.

### [🟡 Major] CODE-043: A test helper body is copied into a second test file
* **Location**: `crates/ai_gym/tests/tool_merge.rs:71-78` (`every_form_tells_the_games_and_the_missing_one`); original at `crates/ai_gym/tests/tool_tournament.rs:161-173`
* **Contributing Lenses**: `contract_readability`
* **Verbatim Evidence**:
  ```rust
  let totals = [
      game.allies_final_victory_points,
      game.axis_final_victory_points,
  ];
  let seats = [&*game.allies, &*game.axis];
  ```
* **What's Wrong**: This rebuilds `words_about_line(game: &GameLine)` from `tool_tournament.rs`, against the rule "never copy a helper". A change to what a game line must tell now has two places to edit.
* **How to Fix**: Move `words_about_line` to `crates/ai_gym/tests/common/tool.rs` and call it from both test files.

### Minor / Nit Findings

| ID | Location | What's Wrong | How to Fix |
| :--- | :--- | :--- | :--- |
| CODE-044 | `crates/ai_gym/src/tournament/saved_records.rs:97-102` (`entry_identities`), printed through `crates/ai_gym/src/wording.rs:25-27` (`game_name`) | Played runs hold entry names to `[A-Za-z0-9._-]{1,64}` (design section 2.2.5), but `merge` takes them straight from JSON files. A hand-edited record can put terminal escape sequences or a very long name into the report and error messages. Names are never used as a path or command. | Call `crate::entry::check_name` on both names of each record at the start of `merge_records` and refuse through `refuse_record`, without echoing the raw name unescaped. First confirm that no legitimate record holds a name outside the pattern. |
| CODE-045 | `crates/ai_gym/src/tournament/pairing.rs:85-91` (`seed_margins`) and `:65` (`pairing_result`) | Victory totals are now any `i64` read from a file. Extreme values can overflow the negation, the addition or the sum: a panic in a debug build, a wrong margin in a release build. Only a corrupt or crafted record can do this. | Use `saturating_neg`, `saturating_add` and a saturating fold, or refuse implausible totals when records are loaded. |
| CODE-046 | `crates/ai_gym/src/cli/merge_command.rs:75-78,94-98` (`record_files`, `json_files`) | No test has a subdirectory whose name ends in `.json`, and the `RecordLoad` error for an unreadable directory is not exercised. | Add `records/old.json/` to `directory_stands_for_its_json_files` and, on Unix, an unreadable-directory case. |
| CODE-047 | `crates/ai_gym/src/tournament/table.rs:258-265` (`TournamentTable::is_delivered`) | The "missing" case of `exit_code_tells_whether_the_table_is_complete` leaves a pairing game and both self-play games missing together, so either clause could be removed and the test would still pass. | Use two cases: only a pairing game missing, and only a self-play game missing. |
| CODE-048 | `crates/ai_gym/src/cli/tournament_command.rs:49-61` (`print_table`), imported by `cli/merge_command.rs:9` | One command module depends on another for shared printing and exit-code logic. | Move `print_table` into `tournament_report.rs` or another module both commands share. |
| CODE-049 | `crates/ai_gym/src/tournament/saved_records.rs:29-32` (`refuse_record`) and `crates/ai_gym/src/results.rs:67-70` (`ScoreResult::new`) | The wording and error code of the "record X: problem" refusal are written twice. | Use one function that takes the record's label and the problem. |
| CODE-050 | `crates/ai_gym/src/cli/merge_command.rs:24-26` (`MergeArguments::candidate`) | The help "Call only for the games of the entry with this name." does not say whether other records are refused, reported missing or left out. | Say that the table holds, and expects, only this entry's games, and that other records are still checked but left out. |
| CODE-051 | `crates/ai_gym/src/cli.rs:67-69` (`run`) | The doc gives exit code 1 for a failed game, build or record, but `merge` also exits with 1 when a game has no record. | Add "or a game is missing" to the exit code 1 case. |
| CODE-052 | `crates/ai_gym/src/tournament.rs:75`, `tournament/pairing.rs:38`, `tournament/self_play.rs:14`, `record.rs:13`, `run.rs:150` | Five doc-comment lines exceed the 100-column Rust style width, and rustfmt does not rewrap comments. | Rewrap the five comments. |
| CODE-053 | `crates/europe_atlantic_harness/tests/capitulation.rs:1-3` and `crates/ai_gym/tests/tool_merge.rs:1` | The module docs name no design goal: `capitulation.rs` cites nothing and `tool_merge.rs` cites sections only. | Add "goal G-9, design section 2.3.6" to `capitulation.rs` and G-6 to `tool_merge.rs`. |

## 3. Recommended Action Plan

1. Fix CODE-038 and add its test.
2. Add the missing tests: CODE-040 and CODE-041, then CODE-046 and CODE-047.
3. Rework record loading in `merge` so full records are not all kept (CODE-039). The checks of CODE-038 belong to the same per-record step, so design the two together.
4. Validate what is read from record files: entry names and totals (CODE-044, CODE-045).
5. Correct the docs and shared code: CODE-042, CODE-043 and CODE-048 to CODE-053.
