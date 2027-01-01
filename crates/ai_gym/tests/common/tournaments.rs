//! Tournament plans on a scratch pack.

use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::time::Duration;

use ai_gym::{Entry, EntrySource, TournamentPlan, TournamentTable, run_tournament};
use sim_core::ScenarioBundle;

use super::games::plain_options;
use super::pack::write_pack;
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
