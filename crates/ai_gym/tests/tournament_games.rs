//! Which games a tournament plays, in which order, and that its table repeats (design §2.2.4; G-6,
//! G-3, INV-1).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GymErrorCode, TournamentTable, run_tournament};
#[cfg(unix)]
use ai_gym::{PairingResult, TournamentPlan};
use common::scenario::small_war;
use common::scratch::ScratchDirectory;
use common::tournaments::{plan, run, standard};
#[cfg(unix)]
use common::{seat_programs::write_idle_seat, tool::PROGRAM, tournaments::program};

/// Two seats of this build, one in process and one in its own, and one that never gives an order.
/// The names are in alphabetical order.
#[cfg(unix)]
fn three_entries(directory: &ScratchDirectory) -> TournamentPlan {
    let entries = vec![
        standard("anvil"),
        program("bugle", PROGRAM.into()),
        program("idler", write_idle_seat(directory)),
    ];
    plan(directory, &small_war(), entries)
}

/// Lists the games of `table` as Allied entry, Axis entry and seed.
fn games(table: &TournamentTable) -> Vec<(&str, &str, u64)> {
    table
        .games
        .iter()
        .map(|game| (game.allies.as_str(), game.axis.as_str(), game.seed))
        .collect()
}

/// Three entries on two seeds play every pair in both seatings and every entry against itself.
#[cfg(unix)]
#[test]
fn every_pair_plays_both_seatings_on_every_seed() {
    let directory = ScratchDirectory::new();
    let table = run(&three_entries(&directory), 4);
    let names = ["anvil", "bugle", "idler"];
    let expected: Vec<_> = names
        .iter()
        .flat_map(|allies| names.iter().map(move |axis| (*allies, *axis)))
        .flat_map(|(allies, axis)| [1939, 1940].map(|seed| (allies, axis, seed)))
        .collect();
    assert_eq!(games(&table), expected);
    let pairings: Vec<_> = table
        .pairings
        .iter()
        .map(|pairing| (pairing.first.as_str(), pairing.second.as_str()))
        .collect();
    assert_eq!(
        pairings,
        [("anvil", "bugle"), ("anvil", "idler"), ("bugle", "idler")]
    );
    let self_play: Vec<_> = table
        .self_play
        .iter()
        .map(|result| result.entry.as_str())
        .collect();
    assert_eq!(self_play, names);
}

/// The table does not depend on the number of workers.
#[cfg(unix)]
#[test]
fn one_and_four_workers_give_the_same_table() {
    let directory = ScratchDirectory::new();
    let plan = three_entries(&directory);
    assert_eq!(run(&plan, 1), run(&plan, 4));
}

/// The two seats of this build play alike, so they get the same results against the third.
#[cfg(unix)]
#[test]
fn seat_kinds_of_one_build_are_equal_contestants() {
    let directory = ScratchDirectory::new();
    let table = run(&three_entries(&directory), 4);
    assert_eq!(table.pairings[0].pairing_margin, 0);
    assert_eq!(
        table.pairings[1].seed_margins,
        table.pairings[2].seed_margins
    );
}

/// Seen from the second entry, a pairing has every figure exchanged.
#[cfg(unix)]
fn exchanged(pairing: &PairingResult) -> PairingResult {
    let mut seed_margins = pairing.seed_margins.clone();
    for seed_margin in &mut seed_margins {
        seed_margin.margin = -seed_margin.margin;
    }
    PairingResult {
        first: pairing.second.clone(),
        second: pairing.first.clone(),
        pairing_margin: -pairing.pairing_margin,
        wins_first: pairing.wins_second,
        wins_second: pairing.wins_first,
        forfeits_first: pairing.forfeits_second,
        forfeits_second: pairing.forfeits_first,
        seed_margins,
        seeds_won_first: pairing.seeds_won_second,
        seeds_won_second: pairing.seeds_won_first,
        seed_margin_min: pairing.seed_margin_max.map(|margin| -margin),
        seed_margin_max: pairing.seed_margin_min.map(|margin| -margin),
        ..pairing.clone()
    }
}

/// Games are listed by the names of their entries and then by seed, in whatever order the plan has
/// them.
#[test]
fn games_are_listed_by_name_and_seed() {
    let directory = ScratchDirectory::new();
    let entries = vec![standard("bugle"), standard("anvil")];
    let mut plan = plan(&directory, &small_war(), entries);
    plan.seeds = vec![1940, 1939];
    let pairs = [
        ("anvil", "anvil"),
        ("anvil", "bugle"),
        ("bugle", "anvil"),
        ("bugle", "bugle"),
    ];
    let expected = pairs.map(|(allies, axis)| [1939, 1940].map(|seed| (allies, axis, seed)));
    assert_eq!(games(&run(&plan, 4)), expected.concat());
}

/// Listing the entries the other way round plays the same games and negates every margin.
#[cfg(unix)]
#[test]
fn reversed_entries_play_the_same_games_with_negated_margins() {
    let directory = ScratchDirectory::new();
    let plan = three_entries(&directory);
    let table = run(&plan, 4);
    let mut reversed_plan = plan;
    reversed_plan.entries.reverse();
    let reversed_table = run(&reversed_plan, 4);
    assert_eq!(reversed_table.games, table.games);
    let mut pairings: Vec<_> = reversed_table.pairings.iter().map(exchanged).collect();
    pairings.reverse();
    assert_eq!(pairings, table.pairings);
}

/// With a candidate only its own games are played.
#[cfg(unix)]
#[test]
fn candidate_plays_only_its_own_games() {
    let directory = ScratchDirectory::new();
    let mut plan = three_entries(&directory);
    plan.candidate = Some("bugle".to_owned());
    let table = run(&plan, 4);
    assert_eq!(table.games.len(), 10);
    assert!(
        table
            .games
            .iter()
            .all(|game| game.allies == "bugle" || game.axis == "bugle")
    );
    assert_eq!(table.pairings.len(), 2);
    assert_eq!(table.self_play.len(), 1);
    assert_eq!(table.self_play[0].entry, "bugle");
}

/// A candidate that is no entry is refused.
#[test]
fn unknown_candidate_is_refused() {
    let directory = ScratchDirectory::new();
    let mut plan = plan(&directory, &small_war(), vec![standard("anvil")]);
    plan.candidate = Some("nobody".to_owned());
    let error = run_tournament(&plan, std::num::NonZeroUsize::MIN).expect_err("no such entry");
    assert_eq!(error.code, GymErrorCode::BadArguments);
}

/// One entry plays only against itself.
#[test]
fn single_entry_plays_only_itself() {
    let directory = ScratchDirectory::new();
    let table = run(&plan(&directory, &small_war(), vec![standard("anvil")]), 2);
    assert_eq!(
        games(&table),
        [("anvil", "anvil", 1939), ("anvil", "anvil", 1940)]
    );
    assert!(table.pairings.is_empty());
}

/// A scenario that cannot be loaded stops the run before any game.
#[test]
fn missing_scenario_is_refused() {
    let directory = ScratchDirectory::new();
    let mut plan = plan(&directory, &small_war(), vec![standard("anvil")]);
    plan.scenario_path = directory.path().join("nothing");
    let error = run_tournament(&plan, std::num::NonZeroUsize::MIN).expect_err("no such pack");
    assert_eq!(error.code, GymErrorCode::ScenarioLoad);
}
