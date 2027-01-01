# Hand-off notes: `ai_gym`

These notes are for the people and machines that use the gym after this cut: how to propose a
candidate AI, what the gym measured on the real pack, what was unclear in its output, and what
other cuts are asked to change.

## How to propose a candidate AI from another machine

A candidate is a commit that changes only `crates/standard_ai/src`. The gym builds a seat program
from it and plays it against the other entries. Nothing of the candidate is merged.

1. Fetch the branch that holds the gym (`cut-18-ai-gym`, later `goal-mode`) and start a branch of
   your own from it, for example `ai-candidate-m1-<topic>`.
2. Change files under `crates/standard_ai/src` only, and raise `AI_VERSION` in
   `crates/standard_ai/src/lib.rs` so the tables tell the versions apart. Commit. A change to any
   other path is not applied to the seat; the gym lists such files of `crates/standard_ai` as
   `paths_not_applied`.
3. Push the branch. That is the whole submission. Do not open a merge request for it.
4. Whoever judges it fetches the branch and runs, from the repository root with `cargo` on the path:

   ```bash
   cargo build --release -p ai_gym
   ```

   ```bash
   ./target/release/ai-gym tournament --entry v1=rev:974c1b5 --entry current=rev:<accepted commit> --entry candidate=rev:<your branch> --candidate candidate --scenario scenarios/europe_atlantic --seeds 1939..1946 --milestones docs/openspec/specs/ai_gym/milestones_draft.toml --format markdown --record-dir <scratch directory>
   ```

   `--candidate` plays only the candidate's games: both seatings against every other entry, and the
   candidate against itself.
5. You can run the same command yourself before pushing. The working tree must have no uncommitted
   change under `crates/` (outside `crates/standard_ai/src`) or in the root manifests, because a
   seat is built from commits.

The gym writes only under `target/ai-gym` (built seats, one directory per pair of baseline commit
and entry commit) and into the record directory you name. It never writes to the repository, and
it never fetches. To clear the work directory, delete `target/ai-gym`; every seat is rebuilt when
it is next needed. A build that was interrupted leaves a partial directory there, which the next
build of the same seat replaces.

## Reading a tournament table

* **Pairing margin** is the comparison that counts. For each seed, the two entries play both
  seatings; the seed margin is the first entry's victory points minus the second entry's, summed
  over those two games, so a side's advantage in the pack cancels. The pairing margin is the sum
  over the seeds. "seeds won a–b" counts seeds by the sign of that margin.
* **"complete games n: X won a, Y won b"** counts games by the winning side's entry. While the
  Allies win every game, this line reads 8 to 8 and says nothing; look at the margin.
* **Milestones** are counted over an entry's self-play games only. A game between two different
  entries shows its own "m of 12" in the games table.
* **"no thresholds given: checks not run"** means the milestone file has no `[competence]` table.
  The draft file has none on purpose; the Standard AI's cut sets the thresholds.
* An entry that could not be built is listed under the excluded entries with the compiler's
  message, and the tool still plays the others. A pairing with a forfeit carries the words
  `proves nothing`.

## What the build measured (2027-01-01, Linux, Ryzen 5 3600X, 12 threads, release build)

| What | Result | Limit (G-8) |
| :--- | :--- | :--- |
| One real-pack game, 150 rounds, in process (`self` against `self`, seed 1939, snapshots every 10 rounds) | 266 s | the 60-minute limit assumes at most 240 s |
| The same game through two process seats | 234 s, same final state hash and the same round figures | at most three times the in-process time |
| Building a seat from a revision | 46 s for the first seat of a baseline, 13 s for the next | not counted |
| Tournament of two entries, eight seeds, 32 games, 12 workers | 18 min 12 s, no forfeit | 60 min |
| Candidate tournament, three entries, eight seeds, 40 games, 12 workers | 28 min 58 s, no forfeit | 75 min |
| A run with an entry that does not build and a seat that never answers (round limit 6, time limit 2 s) | 14 s; exit code 1; no process left behind | |

A single game alone takes 4 to 5 minutes. With 12 games at once on 6 cores each game takes 7 to
10 minutes, so more workers than cores still pays, but less than twice. The candidate with more
units on the map played the slowest games. For a first look at a candidate, four seeds are enough
to see the direction; use the eight recorded seeds for a version that is to be committed.

A candidate made in a separate clone and fetched as a branch was built and played with `git status`
of the main working tree unchanged before and after. Pictures drawn from one record's snapshots
agreed with that record's list of control changes and with its milestone report.

## What was unclear in the output

* "complete games 16: v1 won 8, ground won 8" stands beside "seeds won 0–8" and looks like a
  contradiction. It counts games by the winner's entry, and the Allies won every game. Read the
  margin and the seeds.
* "may not recur" at the end of a forfeit line means that the fault is not repeatable: a second
  run of the same game may end differently (a time limit, a seat that did not start).
* A self-play block of an entry without one complete game still prints its whole milestone table,
  all zeros.
* With a round limit the milestones of later rounds read "not met" although the game never got
  there. The note of each milestone in `ai-gym score` says so ("up to round 6, the last one
  played"); the tournament table does not.
* The compiler message of an entry that does not build is cut to one line of 500 characters. The
  full text is in the JSON form.
* In the hex snapshots a hex of a minor nation shows the major power it sides with as controller,
  and a neutral country's hexes have no controller, like the sea. That is the engine's model, not a
  fault of the record.

## Limits to know

* On targets other than Unix a child process of a killed seat may outlive it (see "On Windows"
  below). On Unix the gym ends the seat's whole process group.
* A seat that no longer reads its input can outlive a run that was interrupted from the keyboard.
  Check for `ai-gym seat` processes after an interrupted run.
* An interrupt from the keyboard ends the gym but not a `cargo`, `git` or `tar` that the seat
  builder had started. The build lock stays held until that program ends, so the next build prints
  "waiting for another build" and starts afterwards. In the trials an orphaned `cargo` ended by
  itself within about 20 seconds. On Windows the lock ends with the gym instead, while that
  program may still be writing (see "On Windows" below).
* Every `git` and `tar` call of the builder has a limit of two minutes and every `cargo` call one
  of thirty minutes. A first seat build on a cold machine compiles the whole workspace and needs
  most of a minute here; a much slower machine could reach the limit.
* When the check for uncommitted changes cannot be made, the run goes on, its header says
  "baseline has uncommitted changes", and standard error gives the real reason.
* `rev:` entries need `git`, `cargo` and `tar` on the path. Without `cargo` every `rev:` entry is
  left out with the message "the program cargo cannot be run".
* Use a release build of the tool for real-pack games. A debug build is about ten times slower.
* A seat program is compiled with the baseline's copy of the gym, so a candidate must keep the
  stable entry of the Standard AI (design §2.7): `play_power_turn`, the report's steps and four
  diagnostics, and the error's code, message and steps.

## Playing one tournament on several machines

A game depends only on the scenario, the seed, the two entries' commits and the baseline commit,
so machines can share the work.

1. Every machine checks out the same commit (the baseline) and builds the tool in release mode.
   It needs `git`, `tar`, a C toolchain and Rust from `rustup`; the repository pins its toolchain.
2. Give each machine its own seeds, for example `--seeds 1939..1942` on one and `1943..1946` on the
   other, with the same entries and `--record-dir`.
3. Copy the record directories to one machine and run
   `ai-gym merge --scenario <path> --milestones <file> --format markdown <directory>...`. It prints
   the table of the whole tournament; add `--candidate <name>` for a candidate tournament. A game
   that no record holds is listed as missing and its pairing is marked "proves nothing". Entries
   are listed by name, so a pairing can show from the other side than in a run's own table.
   `ai-gym score` still gives the per-game results and milestones.
4. The merge refuses records that do not belong together: another scenario, different baseline
   commits, one entry name for two different AIs, or two differing records of one game. Equal
   copies of one record count once.

Before trusting merged results from a machine of another kind (Windows, another processor
family), play one seed on both and compare the records' `final_state_hash`. That comparison
between Linux and Windows has not been made yet. One game occupies one processor thread; twelve
games at once used less than 8 GB of memory here.

## On Windows

Machine 1 ran the gym on Windows on 2027-01-01 (review note
`docs/openspec/peer-notes/m1-review-of-ai_gym.md`). Machine 2 has no Windows, so everything below
that was changed afterwards is checked on Linux only and waits for a run on Windows.

* **What worked there:** `ai-gym play` with a process seat for one round on the real pack,
  `ai-gym score` and `ai-gym merge`.
* **What failed there and was repaired:** `ai-gym build`, and with it every `rev:` entry, failed
  because the builder gave git the work directory in the `\\?\C:\...` form. The builder now makes
  the path absolute without that form, and runs `tar` in the directory of the archive with plain
  names, which the BSD `tar` of Windows and a GNU `tar` from a Git shell both take.
* **Tests:** 29 tests failed there for the same path form in the test fixtures, for `/dev/null`
  and for one expected path with `/`; these are corrected. Of the 97 tests that were compiled on
  Unix only, 38 now run everywhere. 59 stay Unix-only, because their fake seats are shell scripts:
  the faults of a process seat, the tournament results with faulty seats, and the time limit of
  the builder's programs. Replacing the scripts by a small Rust program would let them run on
  Windows too; that is not done.
* **Limits that remain on Windows:**
  * When a time limit ends a `cargo` or a seat, only that one program is ended. A `rustc` or a
    linker under it, or a child of the seat, can run on.
  * After an interrupt from the keyboard during a build the lock is free at once, while `cargo`
    and `rustc` may still be writing. Before the next build, wait until no `cargo` or `rustc` of
    the old one is left, or the two builds can collide in the same directory.
  * Both need a Windows job object that ends the whole tree of programs. It is not built.
* **Line ends.** With git's `core.autocrlf` on, the exported sources of a seat have Windows line
  ends, like the working tree the referee is built from. A difference to Linux would show in the
  comparison of `final_state_hash` named above.

## Requests to other cuts

* **`turn_engine` (Machine 1):** its design should name `ai_gym` as a match host (the referee and
  the seats create engines), and the gym's referee as a native-only reader of `TurnEngine::world()`.
  The gym uses both today.
* **`scenario_schema`:** a public function that loads a playable scenario from a directory or an
  archive path would remove the loader that the gym and the Standard AI's tool each carry. The gym
  cannot take it from `standard_ai`, because it is compiled against older revisions of that crate.
* **Everyone who shares `Cargo.lock` (Machine 1):** this cut moved the lock entry of `serde_json`
  from 1.0.154 to 1.0.158, after the code review reported advisories against the older release.
  The advisories were not verified here. The workspace requirement in the root manifest is
  unchanged.
* **`standard_ai` (this machine):** move `milestones_draft.toml` into the harness as
  `crates/europe_atlantic_harness/history/milestones.toml`, add the `[competence]` thresholds, and
  reword its stable-entry items and goals to the gym's figures (gym design §2.7).

## What the first tournaments showed about the game

These are results of the first runs, recorded here because they decide what comes next. The
entries were AI version 1 (`974c1b5`) and two candidates built from the once-over patches: the
ground-war patch, and the ground-war and economy patches together.

* The Allies won all 72 tournament games. No entry met more than 4 of the 12 milestones; in
  self-play every entry met only H-4, H-6 and H-12 in all eight games.
* The ground-war candidate beat version 1 on all eight seeds (pairing margin 2,470). The candidate
  with the economy patch beat version 1 (5,400) and the ground-war candidate (5,030), again on all
  eight seeds.
* The records show a fault of the scenario pack, not of the AI: Warsaw falls between rounds 8 and
  18 and Paris between rounds 33 and 46, yet Poland and France never capitulate, and Berlin changes
  hands without Germany capitulating. The capitulation thresholds and events of the pack are the
  first thing to correct.
