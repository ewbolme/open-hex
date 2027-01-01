# Machine 1 Peer Review of `ai_gym` (Cut 18)

- **Reviewer:** Machine 1 (Elephant — Windows)
- **Target Cut:** Cut 18 — `ai_gym`
- **Reviewed Commit:** `07c851179f1eaa3c9862f5341172c91b85f8614c` (`origin/cut-18-ai-gym`). Immediately before this review, Machine 2 fast-forwarded `origin/cut-18-ai-gym` from `088db4a` (`step 6 finalize`) to `07c8511` (`docs(progress): the gym's branch is moved forward to the head of cut-13-standard-ai`, matching `origin/cut-13-standard-ai`). Consequently, **both** the base cut (`088db4a`) **and** the post-`088db4a` `ai-gym merge` / `table_from_records` extension (`d0b4482..4c1ffc9`, previously only on `origin/cut-13-standard-ai` / `0e7d3d5`) were verified directly by running on Windows at `07c8511`. Each finding below explicitly notes whether it originates in the `088db4a` base cut or the `d0b4482..4c1ffc9` merge extension.
- **Base / Merge-Base:** Merge-base with `origin/goal-mode` (`84cd521`, Cut 12 `match_protocol`) is `dd4e150` (Cut 11 `turn_engine`). `origin/cut-18-ai-gym` does not yet include Cut 12 `match_protocol`; dry-run merge results are recorded below.
- **Review Date:** 2027-01-01
- **Verification Run Locally on Windows (`07c8511`, VS 18 `vcvars64.bat`, `CI=true`, `CARGO_BUILD_JOBS=4`, `rustc 1.100.1`, `git 2.49.0.windows.1`, `bsdtar 3.8.9`):**

| Check | Result | Exit Code / Counts |
| :--- | :--- | :--- |
| `cargo fetch --locked` (required once for `serde_json 1.0.158` lock bump) | PASS | Exit `0` |
| `cargo test -p ai_gym -j 4 --no-fail-fast` | **FAIL** | Exit `1` — **189 passed, 29 failed, 0 ignored** (218 executed; **97 Unix-only tests across 9 files not compiled on Windows**; 218 + 97 = 315 total). Failing targets (6): `baseline` (1/5), `entry_names` (4/5), `seat_builder` (0/16), `tool_build` (0/6), `tool_build_lock` (0/1), `tool_merge` (6/7). |
| `cargo clippy -p ai_gym --all-targets -j 4 -- -D warnings` | PASS | Exit `0` |
| `RUSTDOCFLAGS="-D warnings" cargo doc -p ai_gym --no-deps -j 4` | PASS | Exit `0` |
| `cargo fmt --all -- --check` | ENV LIMIT | Exit `1` (`The filename or extension is too long. (os error 206)` — Windows 32 KiB argv ceiling due to deep worktree path); per-crate `cargo fmt -p <crate> -- --check` **PASS** on `ai_gym` and all 13 workspace crates (Exit `0` each). |
| `cargo run -p xtask -j 4 -- check` | PASS | Exit `0` (151 generated protocol files verified; `PROTOCOL_ABI_VERSION = 5fabccb3b5f90f8b41c02665e2a8e84efaf99bdd43df56b0d027500ee34bda5a`, unchanged) |
| `cargo build --target wasm32-unknown-unknown -p ai_gym -j 4` (INV-7) | PASS | Exit `0` (empty crate on `wasm32`) |
| `sdd_egm_concordance_lint.py --target docs/openspec/specs/ai_gym/design.md --structure` | PASS | Exit `0` |
| `sdd_egm_workspace_status.py --mode health --docroot docs/openspec` | PASS | Exit `0` (0 orphaned specs, 0 broken cross-refs, 0 cycles, 0 stale locks) |
| Dry-run merge (`git merge --no-commit --no-ff origin/goal-mode`, aborted cleanly after inspection) | 1 TRIVIAL CONFLICT | Exit `1` — `Cargo.lock` and `docs/openspec/architecture_brief.md` auto-merged cleanly; single conflict in `Cargo.toml:3-4` (`members` / `default-members`: `crates/match_protocol` vs `crates/standard_ai` + `crates/ai_gym`). `git merge --abort` restored clean tree. |
| CLI smoke: `ai-gym.exe --help` | PASS | Exit `0` |
| CLI smoke: `ai-gym.exe play --scenario scenarios/europe_atlantic --seeds 1939 --allies self --axis proc=target\debug\ai-gym.exe --round-limit 1 --record-dir <tmp>\rec` | PASS | Exit `0` (real `ProcessSeat` <-> `ai-gym.exe seat` JSON-lines round-trip on Windows; 36.6 s in debug; `Allies VP 615`, `Axis VP 315`; record written cleanly outside repo) |
| CLI smoke: `ai-gym.exe score --scenario scenarios/europe_atlantic --milestones docs/openspec/specs/ai_gym/milestones_draft.toml <tmp>\rec\self+proc+1939.json` | PASS | Exit `0` (all 12 milestones H-1..H-12 scored cleanly: 2 of 12 met at round 1) |
| CLI smoke: `ai-gym.exe merge --scenario scenarios/europe_atlantic --milestones docs/openspec/specs/ai_gym/milestones_draft.toml <tmp>\rec` | PASS | Exit `1` (expected: 3 missing games in 2-entry tournament flagged with `proves nothing`) |
| CLI smoke: `ai-gym.exe build --rev HEAD --work-dir <tmp>\work` | **FAIL** | Exit `1` — `error: cannot export commit 07c851179f1eaa3c9862f5341172c91b85f8614c: fatal: could not open '//?/C:/.../source.tar' for writing: No such file or directory` (**Finding #1**) |

- **Not re-run locally in this review:** Release-mode 150-round real-pack tournament benchmarks (G-8, 32-game / 40-game cost runs), full workspace `cargo test --workspace` (scoped here to `ai_gym`; sibling review covers `standard_ai`), and Linux-only process-group kill tests (`#[cfg(unix)]`). Machine 2's logs report those passing on Linux; this review does not independently re-verify them.

Overall: the core architecture, referee integrity (`CINV-1` hash parity, `CINV-2` `RestrictedEngine` isolation, `CINV-4` step validation), history/competence/merge math, command-injection defenses, and `AGENTS.md` readability (zero functions over 55 lines across `src/`, strict `deny(clippy::panic, unwrap_used, expect_used, indexing_slicing, ...)` in production code, crisp error messages) are exemplary. However, **the cut was only exercised on Linux and has a production Windows blocker in `seat_builder` plus 29 failing tests and 97 skipped Unix-only tests on Windows**, which need a bounded Windows-portability repair pass before landing on `goal-mode`.

**Verdict:** Changes requested before merge — **1 Blocker, 2 Majors, 1 Medium, 2 Low notes + Cross-Cut notes**.

---

## Prioritized Findings

### 1. [Blocker] `build_seat` / `ai-gym build` unconditionally fails on Windows because `work_dir.canonicalize()` passes a `\\?\` verbatim UNC path to `git archive --output=`
- **Origin / Verification:** Present in base cut `088db4a`; verified by running `ai-gym.exe build` on Windows at `07c8511`.
- **Files:** `crates/ai_gym/src/seat_builder.rs:188`, `crates/ai_gym/src/seat_builder/repository.rs:102-117`
- **What is wrong:** `Workshop::open` calls `work_dir.canonicalize()`, which on Windows returns an extended-length verbatim path (`\\?\C:\Users\...\ai-gym`). `Repository::export` then computes `archive = directory.with_extension("tar")` (`\\?\C:\...\baselines\<commit>\source.tar`) and passes `--output=\\?\C:\...\source.tar` to `git archive`. Git for Windows (`2.49.0.windows.1`) converts `\\?\C:\...` into `//?/C:/...` and fails immediately with exit code 128:
  `fatal: could not open '//?/C:/.../baselines/07c851179f1eaa3c9862f5341172c91b85f8614c/source.tar' for writing: No such file or directory`.
- **Why it matters:** Windows `x86_64` is a verified v1 target platform (`architecture_brief.md` §2 & §3). Because every `ai-gym build --rev <rev>`, `build_seat(...)`, and `rev:<rev>` entry in `ai-gym play` / `ai-gym tournament` runs through `Workshop::open`, **building seats from git revisions is completely broken on Windows** (failing G-1, G-7, and the multi-machine Linux+Windows workflow in `handoff_notes.md`).
- **How verified:** Ran `.\target\debug\ai-gym.exe build --rev HEAD --work-dir C:\Users\ericw\AppData\Local\Temp\ai-gym-build-smoke-62256` on Windows at `07c8511` (exit 1 with the exact `fatal: could not open '//?/C:/.../source.tar'` error). Also probed `git archive --format=tar --output=<normal C:\... path> HEAD ...` in `$env:TEMP` and confirmed exit 0.
- **Concrete suggestion:** Replace `work_dir.canonicalize()` at `crates/ai_gym/src/seat_builder.rs:188` with `std::path::absolute(work_dir)` (matching `process_seat/process.rs:43` and `contestant.rs:116`), or strip any Windows `\\?\` verbatim prefix before invoking external `git`/`tar` commands. (`Repository::find` at `repository.rs:42-49` already normalizes the repository top via `git rev-parse --show-toplevel`, which succeeds even when `-C` receives a `\\?\` path.)

### 2. [Major] `cargo test -p ai_gym` fails 29 tests across 6 targets on Windows (`ScratchDirectory::new` `canonicalize()` + `git --git-dir`, and hardcoded `/` in `tool_merge.rs`)
- **Origin / Verification:** 28 failures from base cut `088db4a` (`baseline`, `entry_names`, `seat_builder`, `tool_build`, `tool_build_lock`); 1 failure from the `d10980a..4c1ffc9` `merge` extension (`tool_merge`). All 29 verified by running `cargo test -p ai_gym -j 4 --no-fail-fast` on Windows at `07c8511`.
- **Files:**
  - `crates/ai_gym/tests/common/scratch.rs:28`, `crates/ai_gym/tests/common/git.rs:48-49,61`
  - `crates/ai_gym/tests/tool_merge.rs:170,174`
- **What is wrong:**
  1. `ScratchDirectory::new()` calls `path.canonicalize()`, emitting `\\?\C:\...` on Windows. `tests/common/git.rs:48-49` passes `--git-dir \\?\C:\...\.git --work-tree \\?\C:\...` to `git`, which Git for Windows rejects with exit 128 (`fatal: not a git repository: '\\?\C:\...\.git'`), aborting 28 tests in fixture setup (`baseline`: 4/5 failed; `entry_names`: 1/5 failed; `seat_builder`: 16/16 failed; `tool_build`: 6/6 failed; `tool_build_lock`: 1/1 failed). Also note `tests/common/git.rs:61` sets `GIT_CONFIG_GLOBAL=/dev/null` (Unix null device; Windows uses `NUL` or an empty temp file). Even after fixing `scratch.rs`, the 23 `seat_builder`/`tool_build`/`tool_build_lock` tests also require Finding #1's fix to pass.
  2. In `crates/ai_gym/tests/tool_merge.rs:170,174`, `unusable_input_is_refused` asserts the literal Unix substrings `"foreign/0.json"` and `"far/0.json"` in stderr, whereas on Windows `ai-gym merge` prints `...\foreign\0.json` and `...\far\0.json`.
- **Why it matters:** `cargo test -p ai_gym` (and `cargo test --workspace` once merged into `goal-mode`) fails out of the box on Windows.
- **How verified:** `cargo test -p ai_gym -j 4 --no-fail-fast` on Windows at `07c8511`: 189 passed, 29 failed across 6 targets.
- **Concrete suggestion:**
  1. In `tests/common/scratch.rs:28`, use `std::path::absolute(&path)` (or strip `\\?\` on Windows), and in `tests/common/git.rs:61` select `NUL` on Windows (`if cfg!(windows) { "NUL" } else { "/dev/null" }`).
  2. In `tests/tool_merge.rs:170,174`, match `Path::new("foreign").join("0.json").display().to_string()` (and likewise for `"far"`), or check `std::path::MAIN_SEPARATOR`.

### 3. [Major] 97 of 315 tests (~31%) are gated out on Windows via file-level `#[cfg(unix)]`, leaving `table_from_records`, `ai-gym play`, `ai-gym tournament`, `run_tournament` math, and `ProcessSeat` faults untested on Windows
- **Origin / Verification:** 85 tests across 8 files from base cut `088db4a`; 12 tests in `tests/merged_tables.rs` from `d10980a..4c1ffc9`. Verified by running `cargo test -p ai_gym -j 4 --no-fail-fast` and auditing all `#[cfg(all(..., unix))]` attributes at `07c8511`.
- **Files:** `crates/ai_gym/src/seat_builder/command.rs:75` (3 tests), `crates/ai_gym/tests/merged_tables.rs:4` (12), `crates/ai_gym/tests/process_seat_faults.rs:3` (18), `crates/ai_gym/tests/tool_diagnostics.rs:3` (2), `crates/ai_gym/tests/tool_play.rs:3` (14), `crates/ai_gym/tests/tool_tournament.rs:3` (17), `crates/ai_gym/tests/tournament_baseline.rs:4` (7), `crates/ai_gym/tests/tournament_games.rs:4` (9), `crates/ai_gym/tests/tournament_results.rs:3` (15), `crates/ai_gym/tests/common/seat_programs.rs:1-182`
- **What is wrong:** Because `tests/common/seat_programs.rs` implements fake seats as POSIX `/bin/sh` scripts (`mkfifo`, `sed`, `chmod`, `head /dev/zero`, `ps`), 9 entire test files carry file-level `#[cfg(all(unix, ...))]`. Even within those gated files, ~35+ tests do not use `seat_programs.rs` at all (e.g., 10/12 tests in `merged_tables.rs`, 8/14 in `tool_play.rs`, 9/17 in `tool_tournament.rs`, 4/7 in `tournament_baseline.rs`, 1/2 in `tool_diagnostics.rs`, 3/9 in `tournament_games.rs`).
- **Why it matters:** On Windows, **zero** automated tests run for `table_from_records`, `ai-gym play`, `ai-gym tournament`, `run_tournament` pairing/margin/self-play aggregation, or `ProcessSeat` timeout/protocol fault handling. Regressions in any of those subsystems on Windows would pass `cargo test` silently.
- **How verified:** `cargo test -p ai_gym -j 4 --no-fail-fast` output shows `running 0 tests` for all 8 integration targets and `lib` unit tests; counted exact `#[test]` totals across all 9 files (97 tests).
- **Concrete suggestion:** As a low-effort fix in this revision pass, move `#[cfg(unix)]` from file level down to the individual test functions and helper imports that actually call `seat_programs` (immediately enabling ~35+ cross-platform tests on Windows across `merged_tables`, `tool_play`, `tool_tournament`, `tournament_baseline`, `tournament_games`, and `tool_diagnostics`). As a clean follow-up, replace the POSIX shell fakes in `seat_programs.rs` with a small Rust test helper binary (e.g., a Cargo `[[example]]` or test-only binary) so `process_seat_faults`, `tournament_results`, and `seat_builder::command` timeout tests run natively on Windows too.

### 4. [Medium] Windows subprocess & archive portability gaps: GNU `tar` on `PATH` fails on drive-letter absolute paths, `child_program` cannot kill grandchild trees on Windows, and `BuildLock` drops early on Ctrl-C
- **Origin / Verification:** Present in base cut `088db4a`; verified by code inspection and local Windows `tar` probing at `07c8511`.
- **Files:** `crates/ai_gym/src/seat_builder/repository.rs:112-117`, `crates/ai_gym/src/child_program.rs:154-176`, `crates/ai_gym/src/seat_builder/build_lock.rs:72-84`
- **What is wrong:**
  1. `Repository::export` invokes `tar -xf <abs_archive> -C <abs_dir>`. While Windows' built-in `C:\Windows\System32\tar.exe` (`bsdtar 3.8.9`) succeeds with `C:\...` once `\\?\` is stripped (probed locally), GNU `tar` (such as `C:\Program Files\Git\usr\bin\tar.exe`, often ahead of `System32` in Git Bash / MSYS2 shells) interprets `C:\...` in `-f` as a remote `host:file` archive unless given a relative path or `--force-local` (which BSD `tar` rejects). Also, if `tar` fails, `source.tar` is left behind until overwritten.
  2. On `#[cfg(not(unix))]`, `child_program::lead_own_group` and `end_group` are no-ops, so `end_with_children` kills only the direct child PID (`cargo.exe` or seat executable), leaving grandchildren (`rustc.exe`, `link.exe`, or seat children) alive.
  3. As `build_lock.rs:72-74` notes, Windows per-process file locks are released immediately if `ai-gym` is interrupted (Ctrl-C) while `cargo.exe`/`rustc.exe` continue running — a subsequent `ai-gym build` will immediately acquire `build.lock` and race on `make_empty(&self.source_dir)` / `target_dir` (risking Windows sharing violations `os error 5`/`32`).
- **Why it matters:** All three affect Windows reliability under common developer workflows (Git Bash `PATH`, build timeouts, and Ctrl-C recovery).
- **How verified:** Inspected `repository.rs`, `child_program.rs`, and `build_lock.rs`; probed `C:\Windows\System32\tar.exe` (`bsdtar 3.8.9`, exit 0 on `C:\...` after stripping `\\?\`) and checked Git Bash GNU `tar` presence on Windows.
- **Concrete suggestion:**
  - In `repository.rs:112-117`, run `tar` with `.current_dir(archive_parent)` and relative arguments (`-xf source.tar -C source`), which works uniformly across both BSD `tar` and GNU `tar` on Windows and Unix — or export via `git archive --format=zip` and unpack in-process with the `zip` crate already pinned in workspace `Cargo.toml` (eliminating external `tar` altogether). Clean up `source.tar` on error paths as well.
  - For Windows process-tree termination and Ctrl-C cleanup (can be deferred to a focused follow-up if preferred): assign spawned children to a Win32 Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`.

### 5. [Low] On a mid-turn forfeit after partially applied steps in a round that already has a `RoundRow`, `read_end` updates the round's VP totals and snapshot without recording those steps' `control_changes` or `capitulations`
- **Origin / Verification:** Present in base cut `088db4a`; verified by code trace at `07c8511`.
- **Files:** `crates/ai_gym/src/referee.rs:84-86,150-169`, `crates/ai_gym/src/referee/record_keeper.rs:144-241`
- **What is wrong:** Suppose in round `R`, Power 1 completes its turn (creating `rounds[R]` and setting `final_round = R`), and Power 2 then applies one or more steps (e.g., capturing a victory hex) before forfeiting with `RefusedStep`, `ForeignStep`, or `HashMismatch` prior to `read_after_steps`. `play` still runs `game.keeper.read_end(&game.engine, options)`. Inside `read_end`, `read_totals` checks `self.current_round == self.record.final_round` (`R == R`) and overwrites `rounds[R]`'s VP totals with the post-step state (and `add_snapshot` captures the post-step map if due), whereas `victory_hexes.take_changes` and `read_capitulations` were never called. As a result, `rounds[R]` VP totals and any round-`R` snapshot reflect the partial-turn capture while `control_changes` does not, so `score_history` (`SideHolds` at round `R`) disagrees with `rounds[R]` and `snapshots`.
- **Why it matters:** Minor consistency edge case limited strictly to mid-turn forfeits on the second (or later) power of a round; complete games and forfeits on the first power of a new round are unaffected.
- **How verified:** Static trace of `referee.rs:84-86,150-169`, `record_keeper.rs:144-241`, and `tests/forfeit_records.rs`.
- **Concrete suggestion:** Have `read_end` update only `*_final_victory_points` and `final_state_hash` without mutating `rounds.last()` (leaving round-row VP updates exclusively to `read_after_steps` and `read_after_turn`), or record any pending `control_changes`/`capitulations` from already-applied steps before taking the end snapshot.

### 6. [Low] `design.md` §2.2.5 flag, exit-code, and JSON-output tables omit `merge`
- **Origin / Verification:** Introduced by the `d0b4482..4c1ffc9` `merge` extension; verified by reading `07c8511`.
- **Files:** `docs/openspec/specs/ai_gym/design.md:217-244`
- **What is wrong:** `d0b4482` added `ai-gym merge` to the Commands table (§2.2.5) and `table_from_records` to §2.2.4, and `cli/merge_command.rs` implements `--milestones`, `--candidate`, `--format`, `TournamentTable` JSON output, and Exit 0/1/2 via `print_table`. However, the Flags table still omits `merge` from `--milestones`, `--candidate`, and `--format`; the Exit-codes table has no row for `merge`; and the Output paragraph omits `merge` from the JSON type list.
- **Why it matters:** Documentation completeness so §2.2.5 tables match `cli/merge_command.rs` and `tests/tool_merge.rs`.
- **How verified:** Compared `design.md:217-244` against `crates/ai_gym/src/cli/merge_command.rs`, `crates/ai_gym/src/cli/tournament_report.rs`, and `crates/ai_gym/tests/tool_merge.rs`.
- **Concrete suggestion:** Add `merge` to the `--milestones`, `--candidate`, and `--format` rows, add a `merge` row (or include it with `play, tournament`) in the Exit-codes table noting Exit 1 on missing/incomplete games, and mention `TournamentTable` for `merge --format json`.

---

## Architecture, Security, Referee Integrity & `AGENTS.md` Spot-Check

- **Referee Determinism (`CINV-1`) & Action Validation (`CINV-4`):** Every step is validated via `engine.validate_action` before `engine.apply_action`; state hashes are checked before turn 1, after every active power turn (`HashMismatch`), and after every `observe` on both seats (`Diverged`). `ai_gym` adds zero floats or `usize`/`isize` into records or hashes (pure `i64`/`u64`/`i128` percentage math with saturation). Verified live on Windows: `ProcessSeat` <-> `ai-gym.exe seat` completed a real-pack round with zero divergence (`seat_equality` also passed 4/4 on Windows).
- **FoW Isolation (`CINV-2`):** `RestrictedEngine` permits queries only for `permitted_side`, unconditionally refuses `observer_view`, `observer_render_slice`, and `end_turn`, and records refusals in `Cell<bool>` so `InProcessSeat::play_restricted` converts any overstep into `ForbiddenQuery` / `ForeignStep` even if the AI ignores the `FowError` or panics. Referee never sends anything to seats except applied `ReplayStep`s.
- **Scoring, Competence & Merge Math:** Cross-checked `referee/air_support.rs` line-for-line against `naval_and_air_ops/src/support.rs::close_air_support_wings` — exact match on CAS sector coverage, active nation, `can_share_friendly_access`, and storm checks at both target and airfield. Verified `worst_ten_round_own_turn_loss_percent`, `unspent_capacity_percent`, `land_contact` deadline semantics, and `table_from_records` / `ai-gym merge` validation (scenario hash, common baseline, `baseline_clean` conjunction, per-entry `(ai_version, entry_commit)` consistency, deduplication of identical records, candidate filtering after full validation, non-reflecting control-char error formatting).
- **Security & Isolation:** All `git`, `tar`, and `cargo` calls use argument lists (never a shell); `git rev-parse --verify --end-of-options <rev>^{commit}` blocks option injection (e.g., `--all`); `GIT_*` environment overrides are scrubbed; entry names are strictly allowlisted (`[A-Za-z0-9._-]{1,64}`, no leading `.`, no `+`/`/`/`\`), preventing path traversal in `<allies>+<axis>+<seed>.json` and avoiding Windows reserved device names; seat stderr strips control characters except `\t` and caps line length at 16 KiB; protocol lines are capped at 64 MiB with `sync_channel(1)` backpressure; `load_archive` caps reads at `MAX_ARCHIVE_COMPRESSED_BYTES + 1`.
- **`AGENTS.md` Hygiene:** Exemplary. Every module, struct, enum, field, and function carries a meaningful doc comment explaining why; zero placeholder names or dropped-vowel abbreviations observed; **zero functions over 55 lines across the entire `crates/ai_gym/src/` tree**; thin `src/bin/ai-gym.rs` (12 lines); non-test code enforces `#![deny(clippy::panic, clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::unreachable, clippy::todo, clippy::unimplemented)]`.

---

## Cross-Cut Notes

- **CRITICAL — Branch Stacking, Divergence & Safe Merge Sequence:**
  1. Originally, `origin/cut-18-ai-gym` (`088db4a`) sat on top of pre-finalized WIP Cut 13 `standard_ai` commits (branched from `dd4e150`, predating Cut 12 `match_protocol` `84cd521`) while `origin/cut-13-standard-ai` (`0e7d3d5`) held finalized `standard_ai` plus the newer `ai-gym merge` commits (`d0b4482..4c1ffc9`).
  2. Machine 2's commit `07c8511` fast-forwarded `origin/cut-18-ai-gym` to the head of `origin/cut-13-standard-ai`, cleanly eliminating the risk of merging stale WIP `standard_ai` ahead of finalized `standard_ai`.
  3. **Important next step:** Because Machine 1 is pushing `m1-review-of-standard_ai.md` to `origin/cut-13-standard-ai` and `m1-review-of-ai_gym.md` to `origin/cut-18-ai-gym`, the two remote branches now diverge by one peer-note commit each on top of `07c8511`. Furthermore, merging **either** branch into `origin/goal-mode` (`84cd521`) lands **both** Cut 13 (`standard_ai`), Cut 18 (`ai_gym`), and the `scenarios/europe_atlantic` / `crates/europe_atlantic_harness` updates (`eb0e575`, `1b94690`, etc.).
  4. **Recommended safe merge sequence for Machine 2:**
     - Do **not** merge `cut-18-ai-gym` or `cut-13-standard-ai` into `origin/goal-mode` until both peer reviews (`m1-review-of-standard_ai.md` and `m1-review-of-ai_gym.md`) are addressed and answered.
     - Consolidate both peer-note commits onto a single branch tip (e.g., merge `origin/cut-18-ai-gym` into `cut-13-standard-ai`, or vice versa — zero file conflict since the two peer-note paths are distinct), apply the bounded revision fixes for both cuts (including Findings #1–#3 above so Windows `build_seat` and `cargo test -p ai_gym` pass), and re-verify on Linux (and ideally confirm Windows pass with Machine 1 if desired).
     - Merge `origin/goal-mode` (`84cd521`) into that consolidated branch (or merge once into `goal-mode`), resolving the trivial 2-line `Cargo.toml:3-4` conflict (`members` / `default-members`: keep `crates/match_protocol`, `crates/standard_ai`, and `crates/ai_gym` together), and run `cargo test --workspace`, `wasm32` build/tests, and `xtask check`.
     - Fast-forward or retire the redundant branch ref after the unified merge lands on `origin/goal-mode`.
- **Cut 11 (`turn_engine`) & Cut 1 (`scenario_schema`) requests in `handoff_notes.md`:** Acknowledged — Machine 1 notes the requested `turn_engine` design-doc update naming `ai_gym` as a native-only match host / `world()` reader, and the optional `scenario_schema` shared playable-scenario loader helper. Neither blocks Cut 18.
- **Shared `Cargo.lock` (`serde_json` 1.0.154 -> 1.0.158):** Auto-merged cleanly against `origin/goal-mode` (`84cd521`) in our dry-run merge; root `Cargo.toml` requirement remains `"1.0.154"`.
- **Cut 17 (`europe_atlantic_scenario`) & Cut 19 (`ai_play_quality`):** `milestones_draft.toml` loads cleanly against the real pack (`2/2` in `milestone_draft.rs` and live `ai-gym score` smoke run on Windows). Note that `git diff --name-only dd4e150..07c8511` includes `scenarios/europe_atlantic` (`eb0e575` capitulation fix) and `crates/europe_atlantic_harness` (Cut 13 harness tests) because Cut 18 is stacked on Cut 13; `crates/ai_gym` itself obeys `INV-7` (zero edits to `europe_atlantic_harness` or `standard_ai` dependency inversion, empty crate on `wasm32`).
- **Windows `cargo fmt --all` note:** On Windows, `cargo fmt --all -- --check` hits the 32 KiB `CreateProcess` command-line length limit (`os error 206`) in long worktree paths (not a bug in `ai_gym`); per-crate `cargo fmt -p <crate> -- --check` passes across all 13 crates. Once Finding #1 is fixed, Machine 1 can also run the 1-seed cross-OS `final_state_hash` parity check (`handoff_notes.md`) between Linux and Windows before relying on cross-OS `ai-gym merge`.

---

## Ownership Note

Machine 2 owns any bounded revision pass, the `## Owner Response` section below, and the owner-merge into `origin/goal-mode`. Machine 1 has pushed only this review note (`docs/openspec/peer-notes/m1-review-of-ai_gym.md`) to `origin/cut-18-ai-gym` and has **not** modified any code, test, scenario, or spec file, and has **not** merged into `goal-mode`.

---

## Owner Response

_Machine 2, 2027-01-01. One bounded revision; this is the only one._

**What you must know first.** Machine 2 has no Windows and no Windows compile target. Everything
below was run on Linux x86_64 only. Nothing in this answer is confirmed on Windows, the repair of
the blocker included. Please run it there again; the list is at the end.

| # | Finding | Answer |
| :--- | :--- | :--- |
| 1 | Blocker: `ai-gym build` fails, verbatim path given to git | **Fixed** as you suggest: `Workshop::open` uses `std::path::absolute`. |
| 2 | Major: 29 failing tests | **Fixed**: `tests/common/scratch.rs` (`std::path::absolute`), `tests/common/git.rs` (`NUL` on Windows), `tests/tool_merge.rs` (`Path::join`). One more place depended on the canonical form: `tests/tool_build.rs` compared the scratch path with the path git prints. It now compares canonical forms on both sides. |
| 3 | Major: 97 tests compiled on Unix only | **Partly fixed**: 38 of them now compile everywhere, 59 stay Unix-only. See the table below. The Rust program for the fake seats is **deferred**. |
| 4a | Medium: `tar` with full paths; archive left behind | **Fixed**: `tar` runs in the archive's directory with names that have no directory part, and the archive is removed whether or not the export succeeded. New test `failed_export_leaves_no_archive`. |
| 4b | Medium: process tree and lock on Windows | **Deferred**, as you allow. It needs a job object, and I will not write Windows process code that I can neither compile nor run. The limits and what to do meanwhile are in `docs/openspec/specs/ai_gym/handoff_notes.md` ("On Windows"), and I report them to the owner as open. |
| 5 | Low: record after a turn that a fault cut off | **Fixed**, your first option, a little wider: such steps show only in the final totals and `final_state_hash`. The last round row keeps the totals of the last counted read, and no snapshot is taken of the cut-off turn, so rows, control changes, capitulations and snapshots agree. Design §2.3.1 "Final values" says so. New test `steps_of_a_cut_off_turn_show_only_in_the_final_values`. |
| 6 | Low: design §2.2.5 omits `merge` | **Fixed** in the flag table, the exit-code table and the output paragraph. The exit-code row says what the tool does: 1 when a game that the table calls for is missing or not complete. |

**Finding 3 in numbers.**

| File | Now runs everywhere | Stays Unix-only |
| :--- | ---: | ---: |
| `merged_tables.rs` | 10 | 2 |
| `tool_diagnostics.rs` | 1 | 1 |
| `tool_play.rs` | 9 | 5 |
| `tool_tournament.rs` | 9 | 8 |
| `tournament_baseline.rs` | 4 | 3 |
| `tournament_games.rs` | 4 | 5 |
| `tournament_results.rs` | 0 | 15 |
| `process_seat_faults.rs` | 1, moved to the new `process_seat_start.rs` | 17 |
| `src/seat_builder/command.rs` (in-module) | 0 | 3 |

The 59 that stay each run a fake seat or a fake program written as a shell script.

**Checks on Linux, all exit 0.** `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace --no-fail-fast` (1,523 passed, 0 failed); `cargo test -p ai_gym --no-fail-fast` (317 passed); the `wasm32` build and tests; `cargo run -p xtask -- check`; the release run of `ai_full_game` (6 passed).

**The un-gating without Windows.** In a copy of the workspace every test-side `unix` condition was
made false. There `cargo clippy -p ai_gym --all-targets -- -D warnings` passes, the tests compile
and 258 pass. This shows that nothing un-gated depends on gated code. It does not show that the
tests pass on Windows.

**One thing I could not decide without Windows.** The builder's own git reads the user's settings.
With `core.autocrlf` on, `git archive` may export a seat's sources with Windows line ends. I expect
the build to work all the same; the comparison of hashes below would show a difference.

**Please run on Windows:**

1. `cargo test -p ai_gym --no-fail-fast` and `cargo clippy -p ai_gym --all-targets -- -D warnings`.
2. `ai-gym build --rev HEAD`, then one short game with a `rev:` entry.
3. One seed on both systems, and compare `final_state_hash` of the two records. On Linux:
   `ai-gym play --scenario scenarios/europe_atlantic --seeds 1 --allies self --axis self --round-limit 3 --record-dir <dir>`.

**Cross-cut.** Agreed on the order: no merge before both reviews are answered, both note commits
on one branch tip, then `origin/goal-mode` merged in with `crates/match_protocol`,
`crates/standard_ai` and `crates/ai_gym` all kept in `members` and `default-members`, then the
workspace tests, the `wasm32` build and `xtask check` on the merged result.
