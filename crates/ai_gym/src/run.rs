//! What the games of one run share, and how each is played: seats, record file and progress line.
//! `ai-gym play` and tournaments both play through it.

use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use crate::competence::{CompetenceResult, check_competence};
use crate::contestant::{BuildSite, Contestant};
use crate::entry::{check_name, check_names};
use crate::error::{GymError, GymErrorCode};
use crate::game::{GameJob, GameOptions, SeatSlot, play_game};
use crate::history::{HistoryScore, score_history};
use crate::panic_guard::guarded;
use crate::playable_scenario::PlayableScenario;
use crate::record::GameRecord;
use crate::referee::new_record;
use crate::seat::{Seat, SeatFault};
use crate::seat_builder::{Baseline, resolve_baseline, resolve_revision};
use crate::standard_error::report;
use crate::tournament::{ExcludedEntry, GameLine, TournamentPlan};
use crate::whole_file::write_whole_file;
use crate::wording::{game_name, game_sentence};
use crate::worker_pool::work_on_all;

/// A run that is ready to play.
pub(crate) struct Run<'plan> {
    /// What was asked for.
    plan: &'plan TournamentPlan,
    /// The scenario of every game.
    scenario: PlayableScenario,
    /// Options of every game, baseline included.
    options: GameOptions,
    /// The entries that can play, in the order of the plan.
    contestants: Vec<Contestant>,
    /// The entries that could not be built.
    excluded: Vec<ExcludedEntry>,
}

/// One game to play.
#[derive(Clone, Copy)]
pub(crate) struct Seating<'run> {
    /// Who plays the Allies.
    pub(crate) allies: &'run Contestant,
    /// Who plays the Axis.
    pub(crate) axis: &'run Contestant,
    /// Match seed.
    pub(crate) seed: u64,
}

/// One game that was played.
pub(crate) struct PlayedGame {
    /// Its record.
    pub(crate) record: GameRecord,
    /// Its history score, when the run has milestones.
    pub(crate) history: Option<HistoryScore>,
    /// Its competence checks, when the run has thresholds.
    pub(crate) checks: Option<Vec<CompetenceResult>>,
    /// Name of its record file with the reason why it could not be written.
    pub(crate) unwritten_record: Option<String>,
}

/// What the milestones and the thresholds of a run say about one game.
#[derive(Default)]
struct Scores {
    /// The history score, when the run has milestones.
    history: Option<HistoryScore>,
    /// The competence checks, when the run has thresholds.
    checks: Option<Vec<CompetenceResult>>,
}

impl<'plan> Run<'plan> {
    /// Makes the record directory, resolves the baseline and builds the seats of `plan`, whose
    /// scenario is `scenario`. An entry that cannot be built is left out.
    ///
    /// # Errors
    ///
    /// Returns `BadArguments` for an unusable or repeated entry name and `RecordWrite` for a record
    /// directory that cannot be made.
    pub(crate) fn prepare(
        plan: &'plan TournamentPlan,
        scenario: PlayableScenario,
    ) -> Result<Self, GymError> {
        check_names(&plan.entries, |revision| {
            resolve_revision(&plan.repository, revision).is_ok()
        })?;
        if let Some(record_dir) = &plan.record_dir {
            make_record_dir(record_dir)?;
        }
        let baseline = resolve_baseline(&plan.repository);
        if let Err(error) = &baseline {
            report(&format!("the baseline is unknown: {}", error.message));
        }
        let site = BuildSite {
            repository: &plan.repository,
            work_dir: &plan.work_dir,
            baseline: &baseline,
        };
        let (mut contestants, mut excluded) = (Vec::new(), Vec::new());
        for entry in &plan.entries {
            match Contestant::prepare(entry, &site) {
                Ok(contestant) => {
                    // A revision that did not resolve at the first look may do so now.
                    check_name(&entry.name)?;
                    contestants.push(contestant);
                }
                Err(error) => {
                    report(&format!(
                        "entry {} is left out: {}",
                        entry.name, error.message
                    ));
                    excluded.push(ExcludedEntry {
                        entry: entry.name.clone(),
                        reason: error.message,
                    });
                }
            }
        }
        Ok(Self {
            options: game_options(plan, baseline.ok()),
            plan,
            scenario,
            contestants,
            excluded,
        })
    }

    /// Returns the scenario of every game.
    pub(crate) const fn scenario(&self) -> &PlayableScenario {
        &self.scenario
    }

    /// Returns the options of every game.
    pub(crate) const fn options(&self) -> &GameOptions {
        &self.options
    }

    /// Returns the entries that can play, in the order of the plan.
    pub(crate) fn contestants(&self) -> &[Contestant] {
        &self.contestants
    }

    /// Returns the entries that could not be built.
    pub(crate) fn into_excluded(self) -> Vec<ExcludedEntry> {
        self.excluded
    }

    /// Plays `games` on `worker_count` threads and returns what `finish` makes of each, in the order
    /// of `games`. Each record is written when its game ends.
    pub(crate) fn play<Finished: Send>(
        &self,
        games: &[Seating<'_>],
        worker_count: NonZeroUsize,
        finish: impl Fn(PlayedGame) -> Finished + Sync,
    ) -> Vec<Finished> {
        work_on_all(games, worker_count, |seating| {
            finish(self.play_and_report(seating))
        })
    }

    /// Plays one game, tells its result on standard error and writes its record. A panic ends only
    /// this game.
    fn play_and_report(&self, seating: &Seating<'_>) -> PlayedGame {
        let start = Instant::now();
        let record = self.play_guarded(seating);
        let (record, scores) = match guarded(|| self.score(&record)) {
            Ok(scores) => (record, scores),
            Err(outcome) => {
                let record = GameRecord {
                    outcome,
                    repeatable: true,
                    ..record
                };
                (record, Scores::default())
            }
        };
        report(&format!(
            "{}; {:.1} s",
            game_sentence(&GameLine::new(&record, scores.history.as_ref())),
            start.elapsed().as_secs_f64()
        ));
        let unwritten_record = self
            .plan
            .record_dir
            .as_ref()
            .and_then(|record_dir| write_record(record_dir, &record).err());
        if let Some(problem) = &unwritten_record {
            report(&format!("a record was not written: {problem}"));
        }
        PlayedGame {
            record,
            history: scores.history,
            checks: scores.checks,
            unwritten_record,
        }
    }

    /// Judges the game of `record` by the milestones and the thresholds of the run.
    fn score(&self, record: &GameRecord) -> Scores {
        let Some(expectations) = &self.plan.expectations else {
            return Scores::default();
        };
        let checks = expectations.competence.as_ref().and_then(|thresholds| {
            check_competence(record, thresholds)
                .inspect_err(|error| {
                    report(&format!(
                        "error: {}: the competence checks were not run: {}",
                        game_name(&record.allies_entry, &record.axis_entry, record.seed),
                        error.message
                    ));
                })
                .ok()
        });
        Scores {
            history: Some(score_history(record, expectations)),
            checks,
        }
    }

    /// Plays one game. When it panics outside the referee, the record tells only that.
    fn play_guarded(&self, seating: &Seating<'_>) -> GameRecord {
        let job = GameJob {
            scenario_id: self.scenario.scenario_id.clone(),
            scenario: Arc::clone(&self.scenario.scenario),
            seed: seating.seed,
        };
        guarded(|| self.play_game(&job, seating)).unwrap_or_else(|outcome| {
            let (allies, axis) = (seating.allies.name(), seating.axis.name());
            GameRecord {
                outcome,
                ..new_record(&job, allies.to_owned(), axis.to_owned(), &self.options)
            }
        })
    }

    /// Starts both seats and plays the game `job` between them.
    fn play_game(&self, job: &GameJob, seating: &Seating<'_>) -> GameRecord {
        let start = |contestant: &Contestant| {
            contestant.start_seat(job, &self.plan.scenario_path, self.plan.turn_timeout)
        };
        let (mut allies, mut axis) = (start(seating.allies), start(seating.axis));
        play_game(
            job,
            slot(seating.allies, &mut allies),
            slot(seating.axis, &mut axis),
            &self.options,
        )
    }
}

/// Turns the start of a seat of `contestant` into a slot of the game.
fn slot<'seat>(
    contestant: &Contestant,
    started: &'seat mut Result<Box<dyn Seat>, SeatFault>,
) -> SeatSlot<'seat> {
    match started {
        Ok(seat) => SeatSlot::Ready(seat.as_mut()),
        Err(fault) => SeatSlot::NotStarted {
            entry_name: contestant.name().to_owned(),
            fault: fault.clone(),
        },
    }
}

/// Completes the options of `plan` with the baseline of the run and the values of its thresholds.
fn game_options(plan: &TournamentPlan, baseline: Option<Baseline>) -> GameOptions {
    let (baseline_commit, baseline_clean) = baseline
        .map(|baseline| (baseline.commit, baseline.clean))
        .unzip();
    let mut options = GameOptions {
        baseline_commit,
        baseline_clean,
        ..plan.options.clone()
    };
    let thresholds = plan
        .expectations
        .as_ref()
        .and_then(|expectations| expectations.competence.as_ref());
    if let Some(thresholds) = thresholds {
        options.land_contact_reach = thresholds.land_contact_reach;
        options.support_wing_min_ground_attack = thresholds.support_wing_min_ground_attack;
    }
    options
}

/// Makes the directory of the records.
fn make_record_dir(record_dir: &Path) -> Result<(), GymError> {
    fs::create_dir_all(record_dir).map_err(|error| {
        let message = format!(
            "--record-dir: the record directory {} cannot be made: {error}",
            record_dir.display()
        );
        GymError::new(GymErrorCode::RecordWrite, message)
    })
}

/// Writes `record` into `record_dir` in place of an older one. The error names the file.
fn write_record(record_dir: &Path, record: &GameRecord) -> Result<(), String> {
    let file_name = format!(
        "{}+{}+{}.json",
        record.allies_entry, record.axis_entry, record.seed
    );
    let written = guarded(|| {
        let text = serde_json::to_string(record).map_err(|error| error.to_string())?;
        write_whole_file(&record_dir.join(&file_name), &text).map_err(|error| error.to_string())
    });
    written
        .unwrap_or_else(|_| Err("its writing stopped with a panic".to_owned()))
        .map_err(|problem| format!("{file_name}: {problem}"))
}
