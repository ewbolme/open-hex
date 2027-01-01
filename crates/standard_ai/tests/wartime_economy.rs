//! The capacity rule at war (design §2.3.1, goal G-4): what the other rules may spend, what is left
//! for the production queue, and that a small war economy still completes units when the game is
//! played.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{economy_actions, proposed_items, strategic_candidates, turn_options};
use common::scenario::{
    major_nation, outdate_forces, set_british_factories, start, strained_britain,
};
use economy_and_production::MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;
use fog_of_war::SimulationEngine;
use sim_core::{EconomyAction, TurnAction};
use standard_ai::play_power_turn;
use standard_ai::tuning::WARTIME_NON_PRODUCTION_CAPACITY_PERCENT;
use turn_engine::TurnEngine;

/// Returns the industrial capacity that the active power has left this turn.
fn available_capacity(engine: &TurnEngine) -> i64 {
    let view = engine
        .active_fow_view()
        .expect("fixture: the active side has a view");
    view.economy.stockpiles[engine.active_power()]
        .available_ic
        .get()
}

/// Applies every candidate but the production orders, so that the engine tells what they leave.
fn apply_other_rules(engine: &mut TurnEngine, candidates: &[TurnAction]) {
    for action in economy_actions(candidates) {
        if !matches!(action, EconomyAction::QueueProduction { .. }) {
            let action = TurnAction::Economy {
                action: action.clone(),
            };
            engine
                .apply_action(&action)
                .expect("an economy candidate of a sound plan is accepted");
        }
    }
}

/// What upkeep, research, industry and refit take stays within the share that the rule allows.
#[test]
fn other_rules_leave_production_its_share_of_the_capacity() {
    let mut engine = outdate_forces(&start(strained_britain()));
    let capacity_before = available_capacity(&engine);

    let candidates = strategic_candidates(&engine);
    apply_other_rules(&mut engine, &candidates);

    let spent = capacity_before - available_capacity(&engine);
    let share = capacity_before * i64::from(WARTIME_NON_PRODUCTION_CAPACITY_PERCENT) / 100;
    assert!(spent > 0, "the rules have work to do");
    assert!(spent <= share, "spent {spent} of at most {share}");
}

/// The queue is as long as the capacity that the other rules leave can work on, plus one, which is
/// shorter than the whole capacity would make it.
#[test]
fn the_wartime_queue_is_sized_from_the_capacity_that_is_left() {
    let mut bundle = strained_britain();
    set_british_factories(&mut bundle, 50);
    let mut engine = outdate_forces(&start(bundle));
    let whole_capacity = available_capacity(&engine);

    let candidates = strategic_candidates(&engine);
    apply_other_rules(&mut engine, &candidates);

    let items_for = |capacity: i64| {
        usize::try_from(capacity / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN + 1).expect("item count")
    };
    let remaining = available_capacity(&engine);
    assert!(items_for(remaining) < items_for(whole_capacity));
    assert_eq!(
        proposed_items(&candidates).len(),
        items_for(remaining),
        "{remaining} of {whole_capacity} are left"
    );
}

/// Counts the ground units, wings and ships that Britain owns.
fn british_forces(engine: &TurnEngine) -> usize {
    let entities = engine.world().expect("fixture: sound session").entities();
    let britain = major_nation("uk");
    let units = entities
        .ground_units
        .values()
        .map(|unit| &unit.owner_nation);
    let wings = entities.air_wings.values().map(|wing| &wing.owner_nation);
    let ships = entities.port_ships.values().map(|ship| &ship.owner_nation);
    units
        .chain(wings)
        .chain(ships)
        .filter(|owner| **owner == britain)
        .count()
}

/// A Britain of four factories, with six weak units that ask for more than it has every turn, still
/// finishes a unit within ten rounds.
#[test]
fn a_small_war_economy_still_completes_units() {
    let mut bundle = strained_britain();
    set_british_factories(&mut bundle, 4);
    let mut engine = start(bundle);
    let forces_at_start = british_forces(&engine);

    for _ in 0..10 {
        play_power_turn(&mut engine, &turn_options()).expect("the British turn is played");
        engine.end_turn().expect("the British turn ends");
        engine.end_turn().expect("the idle German turn ends");
    }

    assert!(british_forces(&engine) > forces_at_start);
}
