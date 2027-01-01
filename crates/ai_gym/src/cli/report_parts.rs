//! Parts that the reports of several commands share.

use std::path::Path;

use super::report::{NO_VALUE, Report};
use crate::tournament::{CompetenceTally, GameLine};
use crate::wording::{forfeit_sentence, milestones_met, outcome_words};

/// How many characters of a commit or hash a report shows.
const SHOWN_HASH_CHARACTERS: usize = 12;

/// Shortens a commit or hash; a missing one is unknown.
pub(super) fn short_hash(hash: Option<&str>) -> String {
    hash.map_or_else(
        || "unknown".to_owned(),
        |hash| hash.chars().take(SHOWN_HASH_CHARACTERS).collect(),
    )
}

/// Adds the scenario and the baseline of a run.
pub(super) fn add_run_header(
    report: &mut Report,
    scenario_id: &str,
    bundle_hash: &str,
    baseline_commit: Option<&str>,
    baseline_clean: Option<bool>,
) {
    let warning = if baseline_clean == Some(false) {
        " (baseline has uncommitted changes)"
    } else {
        ""
    };
    report.line(format!(
        "Scenario {scenario_id} (bundle {}), baseline {}{warning}",
        short_hash(Some(bundle_hash)),
        short_hash(baseline_commit)
    ));
}

/// Adds one row per game of `games`. The milestones have a column only when they were judged.
pub(super) fn add_game_table(report: &mut Report, games: &[GameLine]) {
    let mut columns = vec![
        "allies",
        "axis",
        "seed",
        "outcome",
        "round",
        "Allied VP",
        "Axis VP",
    ];
    let has_milestones = games.iter().any(|game| game.history.is_some());
    if has_milestones {
        columns.push("milestones");
    }
    let total = |victory_points: Option<i64>| {
        victory_points.map_or_else(|| NO_VALUE.to_owned(), |total| total.to_string())
    };
    let rows = games
        .iter()
        .map(|game| {
            let mut cells = vec![
                game.allies.clone(),
                game.axis.clone(),
                game.seed.to_string(),
                outcome_words(game),
                game.final_round.to_string(),
                total(game.allies_final_victory_points),
                total(game.axis_final_victory_points),
            ];
            if has_milestones {
                cells.push(milestones_met(game).unwrap_or_else(|| NO_VALUE.to_owned()));
            }
            cells
        })
        .collect();
    report.table(columns, rows);
}

/// Adds a line for every forfeited game of `games`.
pub(super) fn add_forfeits(report: &mut Report, games: &[GameLine]) {
    report.list("Forfeits", games.iter().filter_map(forfeit_sentence));
}

/// Tells where the records were written and which ones were not.
pub(super) fn add_record_files(
    report: &mut Report,
    record_dir: Option<&Path>,
    unwritten_records: &[String],
) {
    if let Some(record_dir) = record_dir {
        let exception = if unwritten_records.is_empty() {
            ""
        } else {
            ", except those listed below"
        };
        report.line(format!(
            "Records written to {}{exception}",
            record_dir.display()
        ));
    }
    report.list(
        "Records that could not be written",
        unwritten_records.iter().cloned(),
    );
}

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

/// Describes a failed check with its power, value and limit. The only check that fails without a
/// value is that of a land contact that never followed.
pub(super) fn failed_check_words(
    major_power_id: &str,
    check: &str,
    value: Option<i64>,
    limit: Option<i64>,
) -> String {
    let value = value.map_or_else(
        || ": contact never followed".to_owned(),
        |value| format!(" {value}"),
    );
    let limit = limit.map_or_else(|| NO_VALUE.to_owned(), |limit| limit.to_string());
    format!("{major_power_id}, {check}{value}, limit {limit}")
}
