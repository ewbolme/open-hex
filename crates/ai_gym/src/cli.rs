//! Arguments, commands and output of the command-line tool `ai-gym` (design §2.2.5).

mod arguments;
mod entry_argument;
mod merge_command;
mod play_command;
mod play_report;
mod report;
mod report_parts;
mod score_command;
mod score_report;
mod seat_command;
mod seed_list;
mod tournament_command;
mod tournament_report;

use std::io::{self, Write};

use clap::{Parser, Subcommand};

use self::arguments::{BuildArguments, GameArguments};
use self::merge_command::MergeArguments;
use self::play_command::PlayArguments;
use self::score_command::ScoreArguments;
use self::seat_command::SeatArguments;
use self::tournament_command::TournamentArguments;
use crate::error::{GymError, GymErrorCode};
use crate::seat_builder::{build_seat, resolve_baseline};
use crate::standard_error::report;

/// Exit code when everything that was asked for was delivered.
const DELIVERED: u8 = 0;
/// Exit code when something that was asked for could not be delivered.
const NOT_DELIVERED: u8 = 1;
/// Exit code when an argument or a file named by one has to be corrected.
const REFUSED: u8 = 2;

/// Plays, compares and scores versions of the Standard AI.
#[derive(Debug, Parser)]
#[command(name = "ai-gym", version)]
pub struct Arguments {
    /// What to do.
    #[command(subcommand)]
    command: Command,
}

/// The commands of the tool. An entry is written `name=source` or just `source`, and a source is
/// `self`, the path of a seat program or `rev:<revision>`.
#[derive(Debug, Subcommand)]
enum Command {
    /// Play one game per seed between two entries.
    Play(PlayArguments),
    /// Play every pairing of the entries in both seatings, and each entry against itself.
    Tournament(TournamentArguments),
    /// Score saved records against a milestone file.
    Score(ScoreArguments),
    /// Build one tournament table from saved records, without playing.
    Merge(MergeArguments),
    /// Build the seat program of a revision and print its path.
    Build(BuildArguments),
    /// Serve one game as a seat over standard input and output. Started by the gym, not by people.
    Seat(SeatArguments),
}

/// Runs the tool and returns its exit code.
///
/// Results go to standard output and diagnostics to standard error. The exit code is `0` when
/// everything was delivered, `1` when a game, a build or a record failed or a game is missing, and
/// `2` when an argument or a file named by one has to be corrected.
pub fn run(arguments: &Arguments) -> u8 {
    let finished = match &arguments.command {
        Command::Play(play) => play_command::run(play),
        Command::Tournament(tournament) => tournament_command::run(tournament),
        Command::Score(score) => score_command::run(score),
        Command::Merge(merge) => merge_command::run(merge),
        Command::Build(build) => run_build(build),
        Command::Seat(seat) => seat_command::run(seat),
    };
    finished.unwrap_or_else(|error| {
        report(&format!("error: {}", error.message));
        exit_code(error.code)
    })
}

/// Returns the exit code of an error (design §2.8).
const fn exit_code(code: GymErrorCode) -> u8 {
    match code {
        GymErrorCode::SeatBuild | GymErrorCode::SeatStart => NOT_DELIVERED,
        GymErrorCode::BadArguments
        | GymErrorCode::ScenarioLoad
        | GymErrorCode::ExpectationsLoad
        | GymErrorCode::RecordLoad
        | GymErrorCode::RecordWrite => REFUSED,
    }
}

/// Builds the seat of a revision and prints the path of its program.
fn run_build(arguments: &BuildArguments) -> Result<u8, GymError> {
    let places = arguments.places.locate();
    let baseline = resolve_baseline(&places.repository)?;
    let seat = build_seat(
        &places.repository,
        &places.work_dir,
        &baseline,
        &arguments.rev,
    )?;
    Ok(print_result(
        &format!("{}\n", seat.program.display()),
        DELIVERED,
    ))
}

/// Prints a `rendered` report and returns `exit_code`, or the code of a failure when there is no
/// report or it cannot be written.
fn print_report(rendered: serde_json::Result<String>, exit_code: u8) -> u8 {
    match rendered {
        Ok(text) => print_result(&text, exit_code),
        Err(error) => {
            report(&format!("error: the result has no JSON form: {error}"));
            NOT_DELIVERED
        }
    }
}

/// Writes the result of a command to standard output and returns `exit_code`, or the code of a
/// failure when the result cannot be written.
fn print_result(text: &str, exit_code: u8) -> u8 {
    let mut standard_output = io::stdout().lock();
    let written = standard_output
        .write_all(text.as_bytes())
        .and_then(|()| standard_output.flush());
    match written {
        Ok(()) => exit_code,
        Err(error) => {
            report(&format!("error: the result cannot be written: {error}"));
            NOT_DELIVERED
        }
    }
}
