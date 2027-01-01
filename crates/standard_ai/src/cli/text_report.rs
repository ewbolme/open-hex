//! The `text` format: one line per game, its round digests and a closing count.

use std::fmt::Display;
use std::io::{self, Write};

use sim_core::{NationId, PlayableSide};

use crate::match_summary::{MatchOutcome, MatchSummary, RoundDigest};

/// Writes the lines of all games and the closing line.
///
/// # Errors
///
/// Returns the error of `output` when it cannot be written.
pub(super) fn write_text_report(
    output: &mut impl Write,
    summaries: &[MatchSummary],
) -> io::Result<()> {
    for summary in summaries {
        writeln!(output, "{}", game_line(summary))?;
        for digest in summary.rounds.iter().flatten() {
            writeln!(output, "  {}", digest_line(digest))?;
        }
    }
    writeln!(output, "{}", closing_line(summaries))
}

/// Describes one game: scenario, seed, outcome, final values and replay result.
fn game_line(summary: &MatchSummary) -> String {
    let replay = match summary.replay_verified {
        Some(true) => ", replay ok",
        Some(false) => ", replay MISMATCH",
        None => "",
    };
    format!(
        "{} seed {}: {}{}{replay}",
        summary.scenario_id,
        summary.seed,
        outcome_text(&summary.outcome),
        final_values_text(summary).unwrap_or_else(|| ", no result".to_owned())
    )
}

/// Names the winner, the round limit or the failure with what is known about it.
fn outcome_text(outcome: &MatchOutcome) -> String {
    match outcome {
        MatchOutcome::Victory { side } => format!("{} win", side_name(*side)),
        MatchOutcome::RoundLimitReached => "round limit reached".to_owned(),
        MatchOutcome::Failed {
            code,
            message,
            turn,
            major_power_id,
        } => {
            let round = turn.map(|turn| format!(" in round {turn}"));
            let power = major_power_id
                .as_ref()
                .map(|power| format!(" in the turn of {power}"));
            format!(
                "failed with {code:?}{}{}: {message}",
                round.unwrap_or_default(),
                power.unwrap_or_default()
            )
        }
    }
}

/// Names a side as the scenario files do.
fn side_name(side: PlayableSide) -> &'static str {
    match side {
        PlayableSide::Allies => "allies",
        PlayableSide::Axis => "axis",
    }
}

/// Continues the outcome with final round, scores and hash, or returns `None` for a game without
/// final values. Each score stands behind the name of its side.
fn final_values_text(summary: &MatchSummary) -> Option<String> {
    let round_label = match summary.outcome {
        MatchOutcome::Victory { .. } | MatchOutcome::RoundLimitReached => " in round",
        // The text of a failure ends with a message, which the round does not continue.
        MatchOutcome::Failed { .. } => ", final round",
    };
    Some(format!(
        "{round_label} {}, VP {}, hash {}",
        summary.final_turn?,
        figures_by_side(summary.allied_victory_points?, summary.axis_victory_points?),
        summary.final_state_hash.as_ref()?
    ))
}

/// Shows a pair of figures, each behind the name of its side, so that no reader has to know which
/// side comes first.
fn figures_by_side(allied: impl Display, axis: impl Display) -> String {
    format!(
        "{} {allied}, {} {axis}",
        side_name(PlayableSide::Allies),
        side_name(PlayableSide::Axis)
    )
}

/// Describes one round: scores, then ground attacks, each by side, and the nations that fell.
fn digest_line(digest: &RoundDigest) -> String {
    let fallen: Vec<&str> = digest.capitulations.iter().map(nation_name).collect();
    let fallen = if fallen.is_empty() {
        String::new()
    } else {
        format!(", fallen: {}", fallen.join(", "))
    };
    format!(
        "round {}: VP {}, ground attacks {}{fallen}",
        digest.turn,
        figures_by_side(digest.allied_victory_points, digest.axis_victory_points),
        figures_by_side(digest.allied_ground_attacks, digest.axis_ground_attacks)
    )
}

/// Returns the identifier of a major power or minor nation.
fn nation_name(nation: &NationId) -> &str {
    match nation {
        NationId::Major { id } => id.as_str(),
        NationId::Minor { id } => id.as_str(),
    }
}

/// Counts the games by their outcome.
fn closing_line(summaries: &[MatchSummary]) -> String {
    let count = |is_counted: fn(&MatchOutcome) -> bool| {
        summaries
            .iter()
            .filter(|summary| is_counted(&summary.outcome))
            .count()
    };
    let allied_victories = count(|outcome| {
        matches!(
            outcome,
            MatchOutcome::Victory {
                side: PlayableSide::Allies
            }
        )
    });
    let axis_victories = count(|outcome| {
        matches!(
            outcome,
            MatchOutcome::Victory {
                side: PlayableSide::Axis
            }
        )
    });
    format!(
        "games: {}, allied victories: {allied_victories}, axis victories: {axis_victories}, \
         stopped at the round limit: {}, failed: {}",
        summaries.len(),
        count(|outcome| matches!(outcome, MatchOutcome::RoundLimitReached)),
        count(|outcome| matches!(outcome, MatchOutcome::Failed { .. })),
    )
}
