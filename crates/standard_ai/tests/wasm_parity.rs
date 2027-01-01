//! Native Rust and `wasm32` play the same game (invariants INV-9 and CINV-1, goal G-3): every test
//! here runs on both targets.
//!
//! Covered are a small game played by the same `run_match`, and a strategic plan for an industrial
//! capacity whose count of paid items needs more than the 32 bits of a `usize` on `wasm32`. The
//! hash that both targets must share is checked on the real pack in
//! `crates/europe_atlantic_harness`.

mod common;

use common::planning::{MAX_PRODUCTION_CANDIDATES, is_production_order, planner_input};
use common::scenario::{MATCH_SEED, front_bundle, match_job, set_peace, small_war, start};
use economy_and_production::MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;
use standard_ai::{MatchOptions, MatchOutcome, plan_strategic_turn, run_match};

/// Smallest industrial capacity that pays for more items than a 32-bit `usize` can count.
const CAPACITY_BEYOND_32_BITS: i64 = (1 << 32) * MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;

/// A small game ends with a victor, its log replays to the same hash, and a second game is equal.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_small_game_is_played_and_repeated() {
    let options = MatchOptions {
        verify_replay: true,
        ..MatchOptions::default()
    };
    let job = match_job(small_war(), MATCH_SEED);

    let summary = run_match(&job, &options);

    let outcome = &summary.outcome;
    assert!(
        matches!(outcome, MatchOutcome::Victory { .. }),
        "{outcome:?}"
    );
    assert_eq!(summary.replay_verified, Some(true));
    assert_eq!(summary, run_match(&job, &options));
}

/// A capacity that pays for 2^32 items or more gives a plan with the most production orders that
/// one plan may hold.
#[cfg_attr(target_arch = "wasm32", wasm_bindgen_test::wasm_bindgen_test)]
#[cfg_attr(not(target_arch = "wasm32"), test)]
fn a_capacity_for_more_items_than_32_bits_count_is_planned() {
    let mut bundle = front_bundle(12, 4);
    // At peace, production may use the whole capacity. Its count of paid items is then a multiple of
    // 2^32, which a conversion that drops the upper bits would turn into zero.
    set_peace(&mut bundle);
    bundle.economy.factory_rules.ic_per_military_factory = CAPACITY_BEYOND_32_BITS;
    let engine = start(bundle);
    let input = planner_input(&engine);
    let economy = &input.view.economy.stockpiles[input.major_power_id];
    let available_capacity = economy.available_ic.get();
    assert!(
        available_capacity >= CAPACITY_BEYOND_32_BITS,
        "fixture: {available_capacity}"
    );
    assert_eq!(available_capacity % CAPACITY_BEYOND_32_BITS, 0, "fixture");

    let plan = plan_strategic_turn(&input).expect("the strategic planner returns a plan");

    let candidates = plan.candidates.iter();
    let production_orders = candidates
        .filter(|action| is_production_order(action))
        .count();
    assert_eq!(production_orders, MAX_PRODUCTION_CANDIDATES, "{plan:?}");
}
