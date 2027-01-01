//! Tournament plans on a scratch pack.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use ai_gym::{Entry, EntrySource, GameRecord, TournamentPlan, TournamentTable};
use ai_gym::{load_expectations, load_record, run_tournament};
use sim_core::ScenarioBundle;

use super::games::plain_options;
use super::milestones::BORDER_MILESTONES;
use super::pack::write_pack;
use super::scenario::{small_war, static_scenario};
use super::scratch::ScratchDirectory;

/// Describes the games of `entries` on `bundle` with the seeds 1939 and 1940. Pack, repository and
/// work directory lie in `directory`; the repository has no commit.
pub fn plan(
    directory: &ScratchDirectory,
    bundle: &ScenarioBundle,
    entries: Vec<Entry>,
) -> TournamentPlan {
    TournamentPlan {
        scenario_path: write_pack(directory, "pack", bundle),
        seeds: vec![1939, 1940],
        entries,
        candidate: None,
        options: plain_options(),
        expectations: None,
        turn_timeout: Duration::from_secs(60),
        record_dir: None,
        repository: directory.path().to_owned(),
        work_dir: directory.path().join("work"),
    }
}

/// Plans one game of the AI of this build against itself, with its record in `records`.
pub fn plan_with_records(directory: &ScratchDirectory) -> TournamentPlan {
    let mut plan = plan(directory, &small_war(), vec![standard("anvil")]);
    plan.seeds = vec![1939];
    plan.record_dir = Some(directory.path().join("records"));
    plan
}

/// Reads the record that [`plan_with_records`] leaves.
pub fn written_record(directory: &ScratchDirectory) -> GameRecord {
    let path = directory.path().join("records/anvil+anvil+1939.json");
    load_record(&path).expect("the record was written")
}

/// Judges the games of `plan` on the small war with [`BORDER_MILESTONES`].
pub fn with_border_milestones(plan: &mut TournamentPlan, directory: &ScratchDirectory) {
    let path = directory.write("milestones.toml", BORDER_MILESTONES);
    let expectations = load_expectations(&path, &static_scenario(small_war()));
    plan.expectations = Some(expectations.expect("fixture: a sound file"));
}

/// Plays `plan` on `workers` threads.
pub fn run(plan: &TournamentPlan, workers: usize) -> TournamentTable {
    let workers = NonZeroUsize::new(workers).expect("fixture: at least one worker");
    run_tournament(plan, workers).expect("the tournament starts")
}

/// Enters the AI of this build.
pub fn standard(name: &str) -> Entry {
    Entry {
        name: name.to_owned(),
        source: EntrySource::InProcess,
    }
}

/// Enters a seat program.
pub fn program(name: &str, path: PathBuf) -> Entry {
    Entry {
        name: name.to_owned(),
        source: EntrySource::Program(path),
    }
}

/// Enters a revision of the plan's repository.
pub fn revision(name: &str, revision: &str) -> Entry {
    Entry {
        name: name.to_owned(),
        source: EntrySource::Revision(revision.to_owned()),
    }
}
