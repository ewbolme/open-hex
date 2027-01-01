//! Whole Standard AI games on the released pack (`standard_ai` goals G-2, G-3 and G-4, invariant
//! INV-2). The eight games with the recorded seeds are played once, as one parallel batch, and
//! every test reads that result.
//!
//! The games take too long in a debug build, so this file is empty there. Run it with
//! `cargo test --release -p europe_atlantic_harness --test ai_full_game`.

#![cfg(all(not(debug_assertions), not(target_arch = "wasm32")))]

mod common;

use std::num::NonZeroUsize;
use std::sync::LazyLock;
use std::thread::available_parallelism;

use common::{minor, released_pack};
use europe_atlantic_harness::ai_game::play_released_pack;
use sim_core::StaticScenario;
use standard_ai::{
    MatchJob, MatchOptions, MatchOutcome, MatchSummary, PowerActivity, StandardAiError, run_batch,
};

/// First and last of the eight recorded seeds.
const RECORDED_SEEDS: std::ops::RangeInclusive<u64> = 1939..=1946;
/// Rounds of war or of land contact from which a power must have been active.
const ROUNDS_THAT_OBLIGE: u32 = 10;
/// Last round in which Poland may fall.
const LAST_ROUND_OF_POLAND: u32 = 26;

/// The result of the one batch of eight games, played once for all tests.
static RECORDED_BATCH: LazyLock<Result<Vec<MatchSummary>, StandardAiError>> =
    LazyLock::new(play_recorded_games);

/// Returns the records of the eight games.
fn recorded_games() -> &'static [MatchSummary] {
    RECORDED_BATCH
        .as_deref()
        .expect("the batch returns its records")
}

/// Options of every game: to the end, with replay verification.
fn options() -> MatchOptions {
    MatchOptions {
        verify_replay: true,
        ..MatchOptions::default()
    }
}

/// Plays the recorded seeds as one batch on all processor threads.
fn play_recorded_games() -> Result<Vec<MatchSummary>, StandardAiError> {
    let bundle = released_pack().bundle;
    let scenario_id = bundle.meta.scenario_id.clone();
    let scenario = StaticScenario::from_bundle(bundle).expect("fixture: the pack is playable");
    let jobs: Vec<MatchJob> = RECORDED_SEEDS
        .map(|seed| MatchJob {
            scenario_id: scenario_id.clone(),
            scenario: scenario.clone(),
            seed,
        })
        .collect();
    let worker_count = available_parallelism().unwrap_or(NonZeroUsize::MIN);
    run_batch(&jobs, &options(), worker_count)
}

/// Calls `check` with the seed and the activity of every power in every recorded game.
fn for_each_activity(check: impl Fn(u64, &PowerActivity)) {
    for game in recorded_games() {
        assert!(!game.power_activity.is_empty(), "seed {}", game.seed);
        for activity in &game.power_activity {
            check(game.seed, activity);
        }
    }
}

/// Every recorded seed gives one game, and each ends with a victor and without an error.
#[test]
fn every_game_ends_with_a_victor() {
    let seeds: Vec<u64> = recorded_games().iter().map(|game| game.seed).collect();
    assert_eq!(seeds, RECORDED_SEEDS.collect::<Vec<_>>());
    for game in recorded_games() {
        assert!(
            matches!(game.outcome, MatchOutcome::Victory { .. }),
            "seed {}: {:?}",
            game.seed,
            game.outcome
        );
    }
}

/// The step log of every game replays to its final hash without the AI.
#[test]
fn every_game_replays_to_the_same_hash() {
    for game in recorded_games() {
        assert_eq!(game.replay_verified, Some(true), "seed {}", game.seed);
    }
}

/// Germany is at war and in contact by land for ten rounds or more in every game, so the two checks
/// below cannot pass for want of a power that they apply to.
#[test]
fn germany_fights_long_enough_to_be_held_to_the_activity_goal() {
    for game in recorded_games() {
        let germany = game
            .power_activity
            .iter()
            .find(|activity| activity.major_power_id.as_str() == "germany")
            .unwrap_or_else(|| panic!("seed {}: no record of Germany", game.seed));
        assert!(
            germany.rounds_at_war >= ROUNDS_THAT_OBLIGE
                && germany.rounds_with_land_contact >= ROUNDS_THAT_OBLIGE,
            "seed {}: {germany:?}",
            game.seed
        );
    }
}

/// A power that is at war for ten rounds or more orders production and invests in research.
#[test]
fn powers_at_war_produce_and_do_research() {
    for_each_activity(|seed, activity| {
        if activity.rounds_at_war >= ROUNDS_THAT_OBLIGE {
            assert!(activity.production_orders > 0, "seed {seed}: {activity:?}");
            assert!(
                activity.research_investments > 0,
                "seed {seed}: {activity:?}"
            );
        }
    });
}

/// A power with land contact in ten rounds or more attacks at least once.
#[test]
fn powers_with_land_contact_attack() {
    for_each_activity(|seed, activity| {
        if activity.rounds_with_land_contact >= ROUNDS_THAT_OBLIGE {
            assert!(activity.ground_attacks > 0, "seed {seed}: {activity:?}");
        }
    });
}

/// Poland falls in time in every game.
#[test]
fn poland_capitulates_early() {
    for game in recorded_games() {
        let fall = game
            .capitulations
            .iter()
            .find(|record| record.nation == minor("poland"))
            .map(|record| record.turn);
        assert!(
            fall.is_some_and(|turn| turn <= LAST_ROUND_OF_POLAND),
            "seed {}: {fall:?}",
            game.seed
        );
    }
}

/// The first recorded seed, played again on its own, gives the record of the batch.
#[test]
fn a_repeated_game_is_equal() {
    let first_game = &recorded_games()[0];
    assert!(matches!(first_game.outcome, MatchOutcome::Victory { .. }));

    assert_eq!(
        play_released_pack(*RECORDED_SEEDS.start(), &options()),
        *first_game
    );
}
