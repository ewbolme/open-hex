//! Arguments and entry function of the command-line tool `standard-ai-batch`. Native only.

use std::io::Write;
use std::num::NonZeroUsize;
use std::path::PathBuf;

use clap::{Parser, ValueEnum};

use crate::error::not_implemented;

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

/// Runs the tool and returns its exit code.
///
/// Results go to `standard_output`, diagnostics and timings to `standard_error`. The exit code is
/// `0` when every game ended, `1` when a game or the batch failed, and `2` when an argument or the
/// scenario is at fault. Until the tool is written it prints one diagnostic and returns `1`.
pub fn run(
    _arguments: &BatchArguments,
    _standard_output: &mut impl Write,
    standard_error: &mut impl Write,
) -> u8 {
    // The exit code still reports the failure when the message cannot be written.
    let _ = writeln!(standard_error, "{}", not_implemented().message);
    1
}
