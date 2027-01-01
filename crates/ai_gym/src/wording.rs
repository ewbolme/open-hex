//! Words about games, shared by the progress lines and the reports.

use crate::record::GameOutcome;
use crate::seat::SeatFault;
use crate::sides::side_name;
use crate::tournament::{GameLine, IncompleteGame, MissingGame};

/// Most characters of a text from a seat or the compiler that a report repeats.
const MAX_FOREIGN_TEXT: usize = 500;

/// Puts `text` from a seat or the compiler on one line and shortens it.
pub(crate) fn brief(text: &str) -> String {
    let line = text
        .split(|character: char| character.is_whitespace() || character.is_control())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if line.chars().count() <= MAX_FOREIGN_TEXT {
        return line;
    }
    line.chars().take(MAX_FOREIGN_TEXT).chain(['…']).collect()
}

/// Names a game by its seats and seed.
pub(crate) fn game_name(allies: &str, axis: &str, seed: u64) -> String {
    format!("{allies} (allies) against {axis} (axis), seed {seed}")
}

/// Tells in a few words how the game of `line` ended.
pub(crate) fn outcome_words(line: &GameLine) -> String {
    match &line.outcome {
        GameOutcome::Victory { side } => format!("{} win", side_name(*side)),
        GameOutcome::RoundLimitReached => match line.winner() {
            Some(side) => format!("round limit, {} ahead", side_name(side)),
            None => "round limit, level".to_owned(),
        },
        GameOutcome::Forfeit { side, .. } => format!("forfeit by {}", side_name(*side)),
        GameOutcome::EngineFailure { message } => format!("engine failure: {}", brief(message)),
    }
}

/// Tells how many milestones the game of `line` met, when the run has some.
pub(crate) fn milestones_met(line: &GameLine) -> Option<String> {
    line.history
        .map(|history| format!("{} of {}", history.met, history.total))
}

/// Tells the whole result of a game in one sentence.
pub(crate) fn game_sentence(line: &GameLine) -> String {
    let mut sentence = format!(
        "{}: {} in round {}",
        game_name(&line.allies, &line.axis, line.seed),
        outcome_words(line),
        line.final_round
    );
    if let (Some(allies), Some(axis)) = (
        line.allies_final_victory_points,
        line.axis_final_victory_points,
    ) {
        sentence.push_str(&format!(", {allies} to {axis} victory points"));
    }
    if let Some(milestones) = milestones_met(line) {
        sentence.push_str(&format!(", {milestones} milestones"));
    }
    if let GameOutcome::Forfeit { fault, .. } = &line.outcome {
        sentence.push_str(&format!("; {}", fault_words(fault)));
    }
    sentence
}

/// Describes a fault with its kind, code and message, marked when it need not happen again.
fn fault_words(fault: &SeatFault) -> String {
    let code = fault
        .code
        .as_ref()
        .map_or_else(String::new, |code| format!(" {}", brief(code)));
    let mark = if fault.kind.is_repeatable() {
        ""
    } else {
        "; may not recur"
    };
    format!("{:?}{code}: {}{mark}", fault.kind, brief(&fault.message))
}

/// Tells who forfeited the game of `line` and why, when it was forfeited.
pub(crate) fn forfeit_sentence(line: &GameLine) -> Option<String> {
    let GameOutcome::Forfeit { side, fault } = &line.outcome else {
        return None;
    };
    Some(format!(
        "{}: {} ({}) at fault, {}",
        game_name(&line.allies, &line.axis, line.seed),
        side_name(*side),
        line.entry_of(*side),
        fault_words(fault)
    ))
}

/// Names a game that is not complete and says which kind of end it had.
pub(crate) fn incomplete_sentence(game: &IncompleteGame) -> String {
    let end = match &game.outcome {
        GameOutcome::Forfeit { side, .. } => format!("forfeit by {}", side_name(*side)),
        _ => "engine failure".to_owned(),
    };
    format!(
        "incomplete: {}, {end}",
        game_name(&game.allies, &game.axis, game.seed)
    )
}

/// Names a game that no record holds.
pub(crate) fn missing_sentence(game: &MissingGame) -> String {
    format!(
        "missing: {}, no record holds this game",
        game_name(&game.allies, &game.axis, game.seed)
    )
}
