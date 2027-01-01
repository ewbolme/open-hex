//! The capacity rule at war (design §2.3.1, goal G-4): what the other rules may spend, what is left
//! for the production queue, and that a small war economy still completes units when the game is
//! played.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{economy_actions, proposed_items, strategic_candidates};
use common::scenario::{
    FIGHTER, INFANTRY, MATCH_SEED, UK_MAIN, add_air_wing, add_ground_unit, add_tech_track, at,
    front_bundle, major_nation, make_sea, outdate_forces, rectangle, set_british_factories,
    set_ground_strength, slug, start, unlock_british_tier,
};
use economy_and_production::MAX_PRODUCTION_IC_PER_ITEM_PER_TURN;
use fog_of_war::SimulationEngine;
use sim_core::{EconomyAction, ScenarioBundle, TurnAction};
use standard_ai::tuning::WARTIME_NON_PRODUCTION_CAPACITY_PERCENT;
use standard_ai::{TurnOptions, play_power_turn};
use turn_engine::TurnEngine;

/// Builds a Britain at war, safe behind a sea, on which every rule but production has far more to
/// do than the capacity rule lets it: weak units, outdated wings, research and a conversion.
fn strained_britain() -> ScenarioBundle {
    let mut bundle = front_bundle(12, 4);
    make_sea(&mut bundle, "channel", rectangle(at(6, 0), at(7, 3)));
    for column in 1..=3 {
        for row in 0..=1 {
            let unit = format!("weak_{column}_{row}");
            add_ground_unit(&mut bundle, &unit, INFANTRY, UK_MAIN, at(column, row));
            set_ground_strength(&mut bundle, &unit, 3_000);
        }
    }
    add_air_wing(&mut bundle, "wing_1", FIGHTER, UK_MAIN, at(0, 0));
    add_air_wing(&mut bundle, "wing_2", FIGHTER, UK_MAIN, at(0, 0));
    add_tech_track(&mut bundle, "equipment", 2);
    unlock_british_tier(&mut bundle, "equipment", 1);
    let fighter = bundle.unit_types.air.get_mut(FIGHTER);
    fighter.expect("fixture: fighter").tech_track = Some(slug("equipment"));
    bundle
}

/// Returns the industrial capacity that the active power has left this turn.
fn available_capacity(engine: &TurnEngine) -> i64 {
    let view = engine
        .active_fow_view()
        .expect("fixture: the active side has a view");
    view.economy.stockpiles[engine.active_power()]
        .available_ic
        .get()
}

/// Applies every non-production candidate to the engine and compares what they took from the
/// available capacity with the share that the rule allows.
#[test]
fn other_rules_leave_production_its_share_of_the_capacity() {
    let mut engine = outdate_forces(&start(strained_britain()));
    let capacity_before = available_capacity(&engine);

    for action in economy_actions(&strategic_candidates(&engine)) {
        if !matches!(action, EconomyAction::QueueProduction { .. }) {
            let action = TurnAction::Economy {
                action: action.clone(),
            };
            engine
                .apply_action(&action)
                .expect("an economy candidate of a sound plan is accepted");
        }
    }

    let spent = capacity_before - available_capacity(&engine);
    let share = capacity_before * i64::from(WARTIME_NON_PRODUCTION_CAPACITY_PERCENT) / 100;
    assert!(spent > 0, "the rules have work to do");
    assert!(spent <= share, "spent {spent} of at most {share}");
}

/// The queue is as long as the capacity that the other rules leave can work on, plus one: at least
/// for the guaranteed share and at most for the whole capacity.
#[test]
fn the_wartime_queue_is_sized_from_the_capacity_that_is_left() {
    let mut bundle = strained_britain();
    set_british_factories(&mut bundle, 50);

    let items = proposed_items(&strategic_candidates(&start(bundle))).len();

    let items_for = |capacity: i64| {
        usize::try_from(capacity / MAX_PRODUCTION_IC_PER_ITEM_PER_TURN + 1).expect("item count")
    };
    let guaranteed = 500 * i64::from(100 - WARTIME_NON_PRODUCTION_CAPACITY_PERCENT) / 100;
    assert!(
        (items_for(guaranteed)..=items_for(500)).contains(&items),
        "{items}"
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
    let options = TurnOptions {
        match_seed: MATCH_SEED,
        prior_standing_orders: None,
    };

    for _ in 0..10 {
        play_power_turn(&mut engine, &options).expect("the British turn is played");
        engine.end_turn().expect("the British turn ends");
        engine.end_turn().expect("the idle German turn ends");
    }

    assert!(british_forces(&engine) > forces_at_start);
}
