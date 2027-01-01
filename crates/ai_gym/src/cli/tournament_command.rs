//! `ai-gym tournament`: the games between several entries and their table.

use std::path::Path;

use clap::Args;

use super::arguments::OutputFormat;
use super::entry_argument::parse_entry;
use super::report::render;
use super::tournament_report::tournament_report;
use super::{DELIVERED, GameArguments, NOT_DELIVERED, print_report};
use crate::error::GymError;
use crate::tournament::{TournamentTable, run_on_scenario};

/// Arguments of `ai-gym tournament`.
#[derive(Debug, Args)]
pub(super) struct TournamentArguments {
    /// An entry: [name=]self, [name=]<seat program> or [name=]rev:<revision>. Give one or more.
    #[arg(long = "entry", value_name = "ENTRY", required = true)]
    entries: Vec<String>,
    /// Play only the games of the entry with this name.
    #[arg(long, value_name = "NAME")]
    candidate: Option<String>,
    /// What the games are played with.
    #[command(flatten)]
    games: GameArguments,
}

/// Plays the tournament and prints its table.
pub(super) fn run(arguments: &TournamentArguments) -> Result<u8, GymError> {
    let places = arguments.games.places.locate();
    let entries = arguments
        .entries
        .iter()
        .map(|entry| parse_entry(entry, &places.repository))
        .collect::<Result<_, _>>()?;
    let (mut plan, scenario) = arguments.games.plan(places, entries)?;
    plan.candidate.clone_from(&arguments.candidate);
    let table = run_on_scenario(&plan, scenario, arguments.games.worker_count())?;
    Ok(print_table(
        &table,
        arguments.games.format,
        arguments.games.record_dir.as_deref(),
    ))
}

/// Prints `table` in the form `format` and returns the exit code that it calls for. When its games
/// were played with a `record_dir`, their records are there.
pub(super) fn print_table(
    table: &TournamentTable,
    format: OutputFormat,
    record_dir: Option<&Path>,
) -> u8 {
    let rendered = render(format, table, || tournament_report(table, record_dir));
    let exit_code = if table.is_delivered() {
        DELIVERED
    } else {
        NOT_DELIVERED
    };
    print_report(rendered, exit_code)
}
