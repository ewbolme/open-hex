//! Parts of a report that tell about games, and the report of `ai-gym play`.

use std::path::Path;

use super::report::Report;
use crate::results::PlayResult;
use crate::tournament::GameLine;
use crate::wording::{forfeit_sentence, milestones_met, outcome_words};

/// How many characters of a commit or hash a report shows.
const SHOWN_HASH_CHARACTERS: usize = 12;
/// What stands for a value that there is not.
const NO_VALUE: &str = "-";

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

/// Describes what `ai-gym play` played.
pub(super) fn play_report(
    results: &[PlayResult],
    record_dir: Option<&Path>,
    unwritten_records: &[String],
) -> Report {
    let mut report = Report::default();
    if let Some(PlayResult { record, .. }) = results.first() {
        add_run_header(
            &mut report,
            &record.scenario_id,
            &record.scenario_bundle_hash,
            record.baseline_commit.as_deref(),
            record.baseline_clean,
        );
    }
    let games: Vec<GameLine> = results
        .iter()
        .map(|result| GameLine::new(&result.record, result.history.as_ref()))
        .collect();
    report.heading("Games");
    add_game_table(&mut report, &games);
    add_forfeits(&mut report, &games);
    add_record_files(&mut report, record_dir, unwritten_records);
    report
}
