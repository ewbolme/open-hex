//! The report of `ai-gym play`.

use std::path::Path;

use super::report::Report;
use super::report_parts::{add_forfeits, add_game_table, add_record_files, add_run_header};
use crate::results::PlayResult;
use crate::tournament::GameLine;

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
