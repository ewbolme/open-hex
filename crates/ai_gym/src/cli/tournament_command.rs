//! `ai-gym tournament`: the games between several entries and their table.

use clap::Args;

use super::GameArguments;
use super::entry_argument::parse_entry;
use super::tournament_report::print_table;
use crate::error::GymError;
use crate::tournament::run_on_scenario;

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
