//! The report and the exit code of a tournament table, for `ai-gym tournament` and `ai-gym merge`.

use std::path::Path;

use super::arguments::OutputFormat;
use super::report::{Report, render};
use super::report_parts::{
    add_forfeits, add_game_table, add_record_files, add_run_header, checks_sentence,
    failed_check_words, short_hash,
};
use super::{DELIVERED, NOT_DELIVERED, print_report};
use crate::tournament::{
    ForfeitCount, IncompleteGame, MissingGame, PairingResult, SelfPlayResult, TournamentTable,
};
use crate::wording::{brief, incomplete_sentence, missing_sentence};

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

/// Describes `table`. When its games were played with a `record_dir`, their records are there.
fn tournament_report(table: &TournamentTable, record_dir: Option<&Path>) -> Report {
    let mut report = Report::default();
    add_header(&mut report, table);
    report.heading("Games");
    add_game_table(&mut report, &table.games);
    for pairing in &table.pairings {
        add_pairing(&mut report, pairing);
    }
    for self_play in &table.self_play {
        add_self_play(&mut report, self_play);
    }
    add_forfeits(&mut report, &table.games);
    report.list(
        "Forfeited games by entry",
        table.forfeits.iter().map(forfeit_count_words),
    );
    report.list(
        "Entries left out",
        table
            .excluded
            .iter()
            .map(|excluded| format!("{}: {}", excluded.entry, brief(&excluded.reason))),
    );
    add_record_files(&mut report, record_dir, &table.unwritten_records);
    report
}

/// Adds the scenario, the baseline, the seeds and the entries.
fn add_header(report: &mut Report, table: &TournamentTable) {
    add_run_header(
        report,
        &table.scenario_id,
        &table.scenario_bundle_hash,
        table.baseline_commit.as_deref(),
        table.baseline_clean,
    );
    let seeds: Vec<String> = table.seeds.iter().map(u64::to_string).collect();
    report.line(format!("Seeds {}", seeds.join(", ")));
    report.heading("Entries");
    let rows = table
        .entries
        .iter()
        .map(|entry| {
            vec![
                entry.name.clone(),
                entry.source.clone(),
                version_words(entry.ai_version),
                short_hash(entry.entry_commit.as_deref()),
            ]
        })
        .collect();
    report.table(vec!["name", "source", "AI version", "commit"], rows);
}

/// Writes an AI version, which is unknown when no seat of the entry started.
fn version_words(ai_version: Option<u32>) -> String {
    ai_version.map_or_else(|| "unknown".to_owned(), |version| version.to_string())
}

/// Adds the figures of a pairing and its incomplete and missing games.
fn add_pairing(report: &mut Report, pairing: &PairingResult) {
    let (first, second) = (&pairing.first, &pairing.second);
    let meaning = match pairing.pairing_margin.signum() {
        1 => format!("above zero, {first} did better"),
        -1 => format!("below zero, {second} did better"),
        _ => "level".to_owned(),
    };
    report.heading(format!(
        "Pairing {first} against {second}: margin {} ({first} minus {second}; {meaning})",
        pairing.pairing_margin
    ));
    if !pairing.valid {
        report.item("not every game is complete, so this margin proves nothing");
    }
    let seed_margins = match (pairing.seed_margin_min, pairing.seed_margin_max) {
        (Some(smallest), Some(largest)) => {
            format!("; seed margins from {smallest} to {largest}")
        }
        _ => String::new(),
    };
    report.item(format!(
        "seeds won {}–{}{seed_margins}",
        pairing.seeds_won_first, pairing.seeds_won_second
    ));
    report.item(format!(
        "complete games {}: {first} won {}, {second} won {}",
        pairing.games, pairing.wins_first, pairing.wins_second
    ));
    if pairing.incomplete.is_empty() && pairing.missing.is_empty() {
        report.item("incomplete games: none");
    }
    add_unfinished_games(report, &pairing.incomplete, &pairing.missing);
}

/// Adds the figures of an entry's self-play, its failed checks and its incomplete and missing
/// games.
fn add_self_play(report: &mut Report, self_play: &SelfPlayResult) {
    report.heading(format!(
        "Self-play {} (AI version {}), complete games {}: Allies won {}, Axis won {}",
        self_play.entry,
        version_words(self_play.ai_version),
        self_play.games,
        self_play.allied_wins,
        self_play.axis_wins
    ));
    let rows = self_play
        .milestones_met
        .iter()
        .map(|tally| {
            vec![
                tally.id.clone(),
                tally.text.clone(),
                format!("met in {}", tally.games_met),
            ]
        })
        .collect();
    report.table(vec!["id", "milestone", "games"], rows);
    report.item(checks_sentence(self_play.competence_checks));
    for failure in &self_play.competence_failures {
        let words = failed_check_words(
            failure.major_power_id.as_str(),
            &failure.check,
            failure.value,
            failure.limit,
        );
        report.item(format!("failed: seed {}, {words}", failure.seed));
    }
    add_unfinished_games(report, &self_play.incomplete, &self_play.missing);
}

/// Adds a line for every game that is not complete and for every one that no record holds.
fn add_unfinished_games(
    report: &mut Report,
    incomplete: &[IncompleteGame],
    missing: &[MissingGame],
) {
    for game in incomplete {
        report.item(incomplete_sentence(game));
    }
    for game in missing {
        report.item(missing_sentence(game));
    }
}

/// Tells how often an entry forfeited in one way.
fn forfeit_count_words(count: &ForfeitCount) -> String {
    let code = count
        .code
        .as_ref()
        .map_or_else(String::new, |code| format!(" {}", brief(code)));
    format!(
        "{}: {:?}{code}, games {}",
        count.entry, count.kind, count.games
    )
}
