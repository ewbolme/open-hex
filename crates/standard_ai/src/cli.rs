//! Arguments and entry function of the command-line tool `standard-ai-batch`. Native only.

mod scenario_source;
mod seed_list;
mod text_report;

use std::io::{self, Write};
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::available_parallelism;

use clap::{Parser, ValueEnum};

use self::scenario_source::load_scenario;
use self::seed_list::parse_seed_list;
use self::text_report::write_text_report;
use crate::batch::{TimedMatch, run_batch_timed};
use crate::match_runner::{MatchJob, MatchOptions};
use crate::match_summary::{MatchOutcome, MatchSummary};

/// Exit code when every game ended.
const EVERY_GAME_ENDED: u8 = 0;
/// Exit code when a game, the batch or the output failed.
const GAME_FAILED: u8 = 1;
/// Exit code when an argument or the scenario is at fault.
const BAD_ARGUMENTS: u8 = 2;

/// Form in which the tool prints its results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    /// Readable lines, one per game, and a closing count.
    Text,
    /// One JSON array of match summaries, without step logs.
    Json,
}

/// Plays AI-versus-AI games on a scenario and prints one record per game.
#[derive(Debug, Clone, PartialEq, Eq, Parser)]
#[command(name = "standard-ai-batch", version)]
pub struct BatchArguments {
    /// Scenario directory or .openhex archive.
    #[arg(long, value_name = "PATH")]
    pub scenario: PathBuf,
    /// Comma-separated seeds and inclusive ranges, for example 1939..1946,7.
    #[arg(long, value_name = "LIST")]
    pub seeds: String,
    /// Worker threads, at least 1 [default: the number of available processor threads].
    #[arg(long, value_name = "COUNT")]
    pub workers: Option<NonZeroUsize>,
    /// Stop each game after this round.
    #[arg(long, value_name = "ROUND")]
    pub round_limit: Option<u32>,
    /// Replay each game's step log and compare the hashes.
    #[arg(long)]
    pub verify_replay: bool,
    /// Include one digest per round in each record.
    #[arg(long)]
    pub round_digests: bool,
    /// Print the wall-clock times of each game to standard error.
    #[arg(long)]
    pub timings: bool,
    /// Form of the results.
    #[arg(long, value_enum, default_value_t = OutputFormat::Text)]
    pub format: OutputFormat,
}

/// Why the tool has no records to print.
struct ToolFailure {
    /// Exit code of the tool.
    exit_code: u8,
    /// What went wrong and, for an argument, what to correct.
    message: String,
}

/// Runs the tool and returns its exit code.
///
/// Results go to `standard_output`, diagnostics and timings to `standard_error`. The exit code is
/// `0` when every game ended, `1` when a game, the batch or the output failed, and `2` when an
/// argument or the scenario is at fault.
pub fn run(
    arguments: &BatchArguments,
    standard_output: &mut impl Write,
    standard_error: &mut impl Write,
) -> u8 {
    let failure = match play_batch(arguments) {
        Ok(games) => match print_games(arguments, games, standard_output, standard_error) {
            Ok(exit_code) => return exit_code,
            Err(error) => ToolFailure {
                exit_code: GAME_FAILED,
                message: format!("the results cannot be written: {error}"),
            },
        },
        Err(failure) => failure,
    };
    // The exit code still reports the failure when the message cannot be written.
    let _ = writeln!(standard_error, "error: {}", failure.message);
    failure.exit_code
}

/// Plays one game per seed. Seeds and scenario are checked before any game starts.
fn play_batch(arguments: &BatchArguments) -> Result<Vec<TimedMatch>, ToolFailure> {
    let seeds = parse_seed_list(&arguments.seeds).map_err(|error| ToolFailure {
        exit_code: BAD_ARGUMENTS,
        message: error.to_string(),
    })?;
    let playable = load_scenario(&arguments.scenario).map_err(|error| ToolFailure {
        exit_code: BAD_ARGUMENTS,
        message: error.message,
    })?;
    let jobs: Vec<MatchJob> = seeds
        .into_iter()
        .map(|seed| MatchJob {
            scenario_id: playable.scenario_id.clone(),
            scenario: Arc::clone(&playable.scenario),
            seed,
        })
        .collect();
    let options = MatchOptions {
        round_limit: arguments.round_limit,
        verify_replay: arguments.verify_replay,
        keep_steps: false,
        record_rounds: arguments.round_digests,
    };
    let worker_count = arguments
        .workers
        .or_else(|| available_parallelism().ok())
        .unwrap_or(NonZeroUsize::MIN);
    run_batch_timed(&jobs, &options, worker_count).map_err(|error| ToolFailure {
        exit_code: GAME_FAILED,
        message: error.to_string(),
    })
}

/// Prints the records, and the timings when asked for, and returns the exit code that the games
/// call for.
fn print_games(
    arguments: &BatchArguments,
    games: Vec<TimedMatch>,
    standard_output: &mut impl Write,
    standard_error: &mut impl Write,
) -> io::Result<u8> {
    if arguments.timings {
        for game in &games {
            writeln!(standard_error, "{}", timings_line(game))?;
        }
    }
    let summaries: Vec<MatchSummary> = games.into_iter().map(|game| game.summary).collect();
    match arguments.format {
        OutputFormat::Text => write_text_report(standard_output, &summaries)?,
        OutputFormat::Json => {
            serde_json::to_writer(&mut *standard_output, &summaries)?;
            writeln!(standard_output)?;
        }
    }
    standard_output.flush()?;
    let has_failure = summaries
        .iter()
        .any(|summary| matches!(summary.outcome, MatchOutcome::Failed { .. }));
    Ok(if has_failure {
        GAME_FAILED
    } else {
        EVERY_GAME_ENDED
    })
}

/// Describes the wall-clock times of one game.
fn timings_line(game: &TimedMatch) -> String {
    let (summary, timings) = (&game.summary, &game.timings);
    format!(
        "{} seed {}: power turn median {} us, worst {} us; game total {} us",
        summary.scenario_id,
        summary.seed,
        timings.power_turn_median_micros,
        timings.power_turn_worst_micros,
        timings.total_micros
    )
}
