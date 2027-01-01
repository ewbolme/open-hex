//! `ai-gym play`: one game per seed with one seating.

use clap::Args;

use super::entry_argument::parse_entry;
use super::play_report::play_report;
use super::report::render;
use super::{DELIVERED, GameArguments, NOT_DELIVERED, print_report};
use crate::error::GymError;
use crate::results::PlayResult;
use crate::run::{PlayedGame, Run, Seating};
use crate::standard_error::report;

/// Arguments of `ai-gym play`.
#[derive(Debug, Args)]
pub(super) struct PlayArguments {
    /// Entry that plays the Allies: [name=]self, [name=]<seat program> or [name=]rev:<revision>.
    #[arg(long, value_name = "ENTRY")]
    allies: String,
    /// Entry that plays the Axis, written in the same way.
    #[arg(long, value_name = "ENTRY")]
    axis: String,
    /// What the games are played with.
    #[command(flatten)]
    games: GameArguments,
}

/// Plays the games and prints their results. Nothing is played when an entry cannot be built.
pub(super) fn run(arguments: &PlayArguments) -> Result<u8, GymError> {
    let places = arguments.games.places.locate();
    let allies = parse_entry(&arguments.allies, &places.repository)?;
    let axis = parse_entry(&arguments.axis, &places.repository)?;
    let mut entries = vec![allies.clone()];
    if axis != allies {
        entries.push(axis);
    }
    let (plan, scenario) = arguments.games.plan(places, entries)?;
    let run = Run::prepare(&plan, scenario)?;
    let seats = match run.contestants() {
        [both] if plan.entries.len() == 1 => Some((both, both)),
        [allies, axis] => Some((allies, axis)),
        _ => None,
    };
    let Some((allies, axis)) = seats else {
        report("error: nothing was played, because an entry cannot be built");
        return Ok(NOT_DELIVERED);
    };
    let seatings: Vec<Seating<'_>> = plan
        .seeds
        .iter()
        .map(|seed| Seating {
            allies,
            axis,
            seed: *seed,
        })
        .collect();
    let games = run.play(&seatings, arguments.games.worker_count(), |game| game);
    Ok(print_games(arguments, games))
}

/// Prints the results of `games` and returns the exit code that they call for.
fn print_games(arguments: &PlayArguments, games: Vec<PlayedGame>) -> u8 {
    let mut results = Vec::with_capacity(games.len());
    let mut unwritten_records = Vec::new();
    for game in games {
        unwritten_records.extend(game.unwritten_record);
        results.push(PlayResult {
            record: game.record,
            history: game.history,
        });
    }
    let is_delivered = unwritten_records.is_empty()
        && results
            .iter()
            .all(|result| result.record.outcome.is_complete());
    let exit_code = if is_delivered {
        DELIVERED
    } else {
        NOT_DELIVERED
    };
    let rendered = render(arguments.games.format, &results, || {
        play_report(
            &results,
            arguments.games.record_dir.as_deref(),
            &unwritten_records,
        )
    });
    print_report(rendered, exit_code)
}
