//! Figures of a tournament's table in games whose results are known (design §2.2.4; G-6). Every
//! tournament here has a seat that is a shell script, so the whole file is for Unix.

#![cfg(all(unix, not(target_arch = "wasm32")))]

mod common;

use ai_gym::{
    CompetenceTally, Entry, ForfeitCount, GameOutcome, MilestoneTally, SeatFaultKind, SeedMargin,
    TournamentPlan, TournamentTable,
};
use common::games::job;
use common::scenario::{OSTEND, border_bundle, hex_mut, small_war};
use common::scratch::ScratchDirectory;
use common::seat_programs::{
    write_dead_seat, write_idle_seat, write_idle_seat_that_quits_as_axis,
    write_idle_seat_that_quits_on_seed, write_stuck_seat,
};
use common::tournaments::{plan, program, run, standard, with_border_milestones};
use sim_core::PlayableSide::{Allies, Axis};

/// Enters two seats that never give an order. The Allies win each of their games by 15 to 13
/// victory points at the last round.
fn two_idlers(directory: &ScratchDirectory) -> Vec<Entry> {
    let idle_seat = write_idle_seat(directory);
    vec![
        program("idler-1", idle_seat.clone()),
        program("idler-2", idle_seat),
    ]
}

/// The advantage of a side cancels in the two seatings of a seed: nobody wins the seed.
#[test]
fn side_advantage_cancels_in_a_pairing() {
    let directory = ScratchDirectory::new();
    let entries = two_idlers(&directory);
    let table = run(&plan(&directory, &small_war(), entries), 4);
    let [pairing] = table.pairings.as_slice() else {
        panic!("two entries give one pairing: {:?}", table.pairings);
    };
    assert_eq!(pairing.games, 4);
    assert_eq!((pairing.wins_first, pairing.wins_second), (2, 2));
    assert_eq!(pairing.pairing_margin, 0);
    let level = |seed| SeedMargin { seed, margin: 0 };
    assert_eq!(pairing.seed_margins, [level(1939), level(1940)]);
    assert_eq!((pairing.seeds_won_first, pairing.seeds_won_second), (0, 0));
    assert!(pairing.valid);
}

/// Counts the games between two entries that the side of `entry` won.
fn wins_of(table: &TournamentTable, entry: &str) -> u32 {
    let won = table.games.iter().filter(|game| {
        let winner = match &game.outcome {
            GameOutcome::Victory { side: Allies } => &game.allies,
            GameOutcome::Victory { side: Axis } => &game.axis,
            other => panic!("fixture: a finished game: {other:?}"),
        };
        game.allies != game.axis && winner == entry
    });
    u32::try_from(won.count()).expect("four games")
}

/// The margins and wins of a pairing are those of its games, and a seed goes to the entry it
/// favours.
#[test]
fn margins_add_up_from_the_games() {
    let directory = ScratchDirectory::new();
    let entries = vec![
        standard("anvil"),
        program("idler", write_idle_seat(&directory)),
    ];
    let table = run(&plan(&directory, &small_war(), entries), 4);
    let margin_on = |seed| {
        let games = table.games.iter().filter(|game| game.seed == seed);
        games
            .filter(|game| game.allies != game.axis)
            .map(|game| {
                let allied_lead = game.allies_final_victory_points.expect("a finished game")
                    - game.axis_final_victory_points.expect("a finished game");
                if game.allies == "anvil" {
                    allied_lead
                } else {
                    -allied_lead
                }
            })
            .sum::<i64>()
    };
    let margins = [margin_on(1939), margin_on(1940)];
    let pairing = &table.pairings[0];
    assert_eq!(pairing.wins_first, wins_of(&table, "anvil"));
    assert_eq!(pairing.wins_second, wins_of(&table, "idler"));
    let found: Vec<_> = pairing
        .seed_margins
        .iter()
        .map(|seed| seed.margin)
        .collect();
    assert_eq!(found, margins);
    assert_eq!(pairing.pairing_margin, margins.iter().sum::<i64>());
    assert_eq!(pairing.seed_margin_min, margins.iter().min().copied());
    assert_eq!(pairing.seed_margin_max, margins.iter().max().copied());
    let seeds_won = |sign: i64| {
        let won = margins.iter().filter(|margin| margin.signum() == sign);
        u32::try_from(won.count()).expect("two seeds")
    };
    assert_eq!(pairing.seeds_won_first, seeds_won(1));
    assert_eq!(pairing.seeds_won_second, seeds_won(-1));
}

/// Wins and margins go to the entry that earned them: the second one wins each game it plays as
/// the Allies by two points, and its games as the Axis are forfeits that count for neither.
#[test]
fn wins_and_margins_go_to_the_entry_that_earned_them() {
    let directory = ScratchDirectory::new();
    let entries = vec![
        program("idler", write_idle_seat(&directory)),
        program(
            "one-sided",
            write_idle_seat_that_quits_as_axis(&directory, &[1939, 1940]),
        ),
    ];
    let table = run(&plan(&directory, &small_war(), entries), 4);
    let pairing = &table.pairings[0];
    assert_eq!((pairing.first.as_str(), pairing.games), ("idler", 2));
    assert_eq!((pairing.wins_first, pairing.wins_second), (0, 2));
    assert_eq!(pairing.pairing_margin, -4);
    let lost = |seed| SeedMargin { seed, margin: -2 };
    assert_eq!(pairing.seed_margins, [lost(1939), lost(1940)]);
    assert_eq!((pairing.seeds_won_first, pairing.seeds_won_second), (0, 2));
}

/// The smallest and the largest seed margin are told apart: the seed 1939 is level, and on 1940 the
/// second entry wins as the Allies by two points and forfeits as the Axis.
#[test]
fn smallest_and_largest_seed_margin_are_told_apart() {
    let directory = ScratchDirectory::new();
    let one_sided_seat = write_idle_seat_that_quits_as_axis(&directory, &[1940]);
    let entries = vec![
        program("idler", write_idle_seat(&directory)),
        program("one-sided", one_sided_seat),
    ];
    let table = run(&plan(&directory, &small_war(), entries), 4);
    let pairing = &table.pairings[0];
    let extremes = (pairing.seed_margin_min, pairing.seed_margin_max);
    assert_eq!(extremes, (Some(-2), Some(0)));
}

/// A game that the Axis wins counts as a win of the Axis.
#[test]
fn win_of_the_axis_is_counted_for_the_axis() {
    let directory = ScratchDirectory::new();
    let mut bundle = small_war();
    hex_mut(&mut bundle, OSTEND).victory_points = 1;
    let table = run(&plan(&directory, &bundle, two_idlers(&directory)), 4);
    let result = &table.self_play[0];
    assert_eq!((result.allied_wins, result.axis_wins), (0, 2));
}

/// A game stopped at the round limit goes to the side ahead.
#[test]
fn round_limit_game_is_won_by_the_side_ahead() {
    let directory = ScratchDirectory::new();
    let entries = two_idlers(&directory);
    let mut plan = plan(&directory, &small_war(), entries);
    plan.options.round_limit = Some(1);
    let table = run(&plan, 4);
    assert_eq!(table.games[0].outcome, GameOutcome::RoundLimitReached);
    let result = &table.self_play[0];
    assert_eq!((result.allied_wins, result.axis_wins), (2, 0));
    assert!(table.pairings[0].valid);
}

/// A game stopped at the round limit with level totals is a draw.
#[test]
fn round_limit_game_with_level_totals_is_a_draw() {
    let directory = ScratchDirectory::new();
    let mut bundle = border_bundle();
    hex_mut(&mut bundle, OSTEND).victory_points = 3;
    let entries = two_idlers(&directory);
    let mut plan = plan(&directory, &bundle, entries);
    plan.options.round_limit = Some(1);
    let table = run(&plan, 4);
    let pairing = &table.pairings[0];
    assert_eq!(pairing.games, 4);
    assert_eq!((pairing.wins_first, pairing.wins_second), (0, 0));
    let result = &table.self_play[0];
    assert_eq!(
        (result.games, result.allied_wins, result.axis_wins),
        (2, 0, 0)
    );
}

/// Plans one seed between the AI of this build and a seat that cannot be started.
fn plan_with_dead_seat(directory: &ScratchDirectory) -> TournamentPlan {
    let entries = vec![
        standard("anvil"),
        program("corpse", write_dead_seat(directory)),
    ];
    let mut plan = plan(directory, &small_war(), entries);
    plan.seeds = vec![1939];
    plan
}

/// A forfeited game makes its pairing invalid and leaves every figure of finished games.
#[test]
fn forfeit_makes_the_pairing_invalid() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_dead_seat(&directory), 2);
    let pairing = &table.pairings[0];
    assert!(!pairing.valid);
    assert_eq!(pairing.games, 0);
    assert_eq!(pairing.pairing_margin, 0);
    assert!(pairing.seed_margins.is_empty());
    assert_eq!(pairing.seed_margin_min, None);
    assert_eq!((pairing.forfeits_first, pairing.forfeits_second), (0, 2));
    let mut incomplete: Vec<_> = pairing
        .incomplete
        .iter()
        .map(|game| (game.allies.as_str(), game.axis.as_str(), game.seed))
        .collect();
    incomplete.sort_unstable();
    assert_eq!(
        incomplete,
        [("anvil", "corpse", 1939), ("corpse", "anvil", 1939)]
    );
}

/// The other games of a run are played in spite of a forfeit.
#[test]
fn forfeit_leaves_the_other_games_alone() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_dead_seat(&directory), 2);
    let self_play = |entry: &str| {
        let result = table.self_play.iter().find(|result| result.entry == entry);
        let result = result.expect("every entry plays itself");
        (result.games, result.incomplete.len())
    };
    assert_eq!(self_play("anvil"), (1, 0));
    assert_eq!(self_play("corpse"), (0, 1));
}

/// Forfeits are counted by entry, fault kind and code.
#[test]
fn forfeits_are_counted_by_entry_kind_and_code() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_dead_seat(&directory);
    let stuck_seat = write_stuck_seat(&directory, &job(small_war()));
    plan.entries = vec![plan.entries.remove(1), program("stuck", stuck_seat)];
    let mut forfeits = run(&plan, 2).forfeits;
    forfeits.sort_by_key(|count| count.entry.clone());
    let count = |entry: &str, kind, code: Option<&str>, games| ForfeitCount {
        entry: entry.to_owned(),
        kind,
        code: code.map(str::to_owned),
        games,
    };
    assert_eq!(
        forfeits,
        [
            count("corpse", SeatFaultKind::Start, None, 3),
            count("stuck", SeatFaultKind::AiError, Some("STUCK"), 1),
        ]
    );
}

/// Plans the self-play of an idle entry on two seeds with the border milestones.
fn plan_with_expectations(directory: &ScratchDirectory) -> TournamentPlan {
    let mut plan = plan(directory, &small_war(), two_idlers(directory));
    plan.entries.truncate(1);
    with_border_milestones(&mut plan, directory);
    plan
}

/// Self-play tallies in how many games each milestone was met.
#[test]
fn self_play_tallies_the_milestones() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_expectations(&directory), 2);
    let tally = |id: &str, text: &str, games_met| MilestoneTally {
        id: id.to_owned(),
        text: text.to_owned(),
        games_met,
    };
    assert_eq!(
        table.self_play[0].milestones_met,
        [
            tally("B-1", "The Allies hold London after the first round", 2),
            tally("B-2", "Germany capitulates at once", 0),
        ]
    );
    let histories: Vec<_> = table
        .games
        .iter()
        .filter_map(|game| game.history)
        .map(|history| (history.met, history.total))
        .collect();
    assert_eq!(histories, [(1, 2), (1, 2)]);
}

/// Self-play tallies the checks of both powers in every game and lists the failed ones: each power
/// leaves one of its three units idle in the rear, and nobody spends anything.
#[test]
fn self_play_tallies_the_checks_and_lists_failures() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_expectations(&directory), 2);
    let result = &table.self_play[0];
    assert_eq!(
        result.competence_checks,
        Some(CompetenceTally {
            applied: 8,
            passed: 4,
            not_applicable: 20,
        })
    );
    let mut failures: Vec<_> = result
        .competence_failures
        .iter()
        .map(|failure| {
            (
                failure.seed,
                failure.major_power_id.as_str(),
                failure.check.as_str(),
                failure.value,
                failure.limit,
            )
        })
        .collect();
    failures.sort_unstable();
    let failure = |seed, power| (seed, power, "rear_idle_units", Some(33), Some(0));
    assert_eq!(
        failures,
        [
            failure(1939, "germany"),
            failure(1939, "uk"),
            failure(1940, "germany"),
            failure(1940, "uk"),
        ]
    );
}

/// Without thresholds no check is tallied, which is not the same as no failed check.
#[test]
fn run_without_thresholds_tallies_no_checks() {
    let directory = ScratchDirectory::new();
    let mut plan = plan_with_expectations(&directory);
    if let Some(expectations) = &mut plan.expectations {
        expectations.competence = None;
    }
    let table = run(&plan, 2);
    assert_eq!(table.self_play[0].competence_checks, None);
    assert_eq!(table.self_play[0].milestones_met.len(), 2);
}

/// Plans two seeds with the border milestones between an idle entry and one that fails on the
/// seed 1940.
fn plan_with_a_lost_seed(directory: &ScratchDirectory) -> TournamentPlan {
    let entries = vec![
        program("idler", write_idle_seat(directory)),
        program(
            "seedless",
            write_idle_seat_that_quits_on_seed(directory, 1940),
        ),
    ];
    let mut plan = plan(directory, &small_war(), entries);
    with_border_milestones(&mut plan, directory);
    plan
}

/// A pairing with a lost seed is invalid, keeps the figures of the other seed and lists the games
/// that are missing.
#[test]
fn invalid_pairing_keeps_the_figures_of_its_finished_games() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_a_lost_seed(&directory), 4);
    let pairing = &table.pairings[0];
    assert!(!pairing.valid);
    assert_eq!(pairing.games, 2);
    assert_eq!((pairing.wins_first, pairing.wins_second), (1, 1));
    let finished_seed = SeedMargin {
        seed: 1939,
        margin: 0,
    };
    assert_eq!(pairing.seed_margins, [finished_seed]);
    let missing_seeds: Vec<_> = pairing.incomplete.iter().map(|game| game.seed).collect();
    assert_eq!(missing_seeds, [1940, 1940]);
}

/// The tallies of an entry's self-play leave out the game that it did not finish.
#[test]
fn self_play_tallies_only_finished_games() {
    let directory = ScratchDirectory::new();
    let table = run(&plan_with_a_lost_seed(&directory), 4);
    let result = &table.self_play[1];
    assert_eq!((result.entry.as_str(), result.games), ("seedless", 1));
    assert_eq!((result.allied_wins, result.axis_wins), (1, 0));
    assert_eq!(result.incomplete.len(), 1);
    let games_met: Vec<_> = result
        .milestones_met
        .iter()
        .map(|tally| tally.games_met)
        .collect();
    assert_eq!(games_met, [1, 0]);
    let checks = CompetenceTally {
        applied: 4,
        passed: 2,
        not_applicable: 10,
    };
    assert_eq!(result.competence_checks, Some(checks));
    let failures = &result.competence_failures;
    assert!(failures.iter().all(|failure| failure.seed == 1939));
}
