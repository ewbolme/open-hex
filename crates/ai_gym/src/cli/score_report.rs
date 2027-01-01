//! The report of `ai-gym score`, and the words about competence checks that a tournament shares.

use super::game_report::{add_forfeits, add_game_table};
use super::report::Report;
use crate::competence::CompetenceResult;
use crate::expectations::Expectations;
use crate::results::ScoreResult;
use crate::tournament::{CompetenceTally, GameLine, HistoryCount};

/// Tells how the checks went; without thresholds there is no tally.
pub(super) fn checks_sentence(tally: Option<CompetenceTally>) -> String {
    match tally {
        Some(tally) => format!(
            "checks: {} applied, {} passed, {} did not apply",
            tally.applied, tally.passed, tally.not_applicable
        ),
        None => "no thresholds given: checks not run".to_owned(),
    }
}

/// Describes a failed check with its power, value and limit.
pub(super) fn failed_check_words(
    major_power_id: &str,
    check: &str,
    value: Option<i64>,
    limit: Option<i64>,
) -> String {
    let number =
        |number: Option<i64>| number.map_or_else(|| "none".to_owned(), |number| number.to_string());
    format!(
        "{major_power_id}, {check} {}, limit {}",
        number(value),
        number(limit)
    )
}

/// Describes the scored records one after the other.
pub(super) fn score_report(results: &[ScoreResult], expectations: &Expectations) -> Report {
    let mut report = Report::default();
    for result in results {
        report.heading(format!("Record {}", result.file));
        let game = game_line(result);
        add_game_table(&mut report, std::slice::from_ref(&game));
        add_milestones(&mut report, result, expectations);
        add_checks(&mut report, result.checks.as_deref());
        add_forfeits(&mut report, &[game]);
    }
    report
}

/// Describes the game of `result` as tournaments do.
fn game_line(result: &ScoreResult) -> GameLine {
    GameLine {
        allies: result.allies.clone(),
        axis: result.axis.clone(),
        seed: result.seed,
        outcome: result.outcome.clone(),
        final_round: result.final_round,
        allies_final_victory_points: result.allies_final_victory_points,
        axis_final_victory_points: result.axis_final_victory_points,
        history: Some(HistoryCount {
            met: result.history.met,
            total: result.history.total,
        }),
    }
}

/// Adds a row for every milestone. The results stand in the order of the file.
fn add_milestones(report: &mut Report, result: &ScoreResult, expectations: &Expectations) {
    let rows = result
        .history
        .milestones
        .iter()
        .zip(&expectations.milestones)
        .map(|(milestone_result, milestone)| {
            let verdict = if milestone_result.met {
                "met"
            } else {
                "not met"
            };
            let round = milestone_result
                .round
                .map_or_else(|| "-".to_owned(), |round| round.to_string());
            vec![
                milestone_result.id.clone(),
                milestone.text.clone(),
                verdict.to_owned(),
                round,
                milestone_result.note.clone(),
            ]
        })
        .collect();
    let columns = vec!["id", "milestone", "verdict", "round", "note"];
    report.table(columns, rows);
}

/// Adds how the checks went and every one that failed.
fn add_checks(report: &mut Report, checks: Option<&[CompetenceResult]>) {
    report.item(checks_sentence(
        checks.map(|checks| CompetenceTally::of(checks.iter())),
    ));
    let failed = checks
        .unwrap_or_default()
        .iter()
        .filter(|check| check.is_failed());
    for check in failed {
        let words = failed_check_words(
            check.major_power_id.as_str(),
            &check.check,
            check.value,
            check.limit,
        );
        report.item(format!("failed: {words}"));
    }
}
