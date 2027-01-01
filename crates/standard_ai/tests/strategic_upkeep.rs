//! Upkeep candidates of `plan_strategic_turn`: who is reinforced or repaired, in which order and
//! how many (design §2.3.1 rule 2, goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{DESTROYER, FIGHTER, INFANTRY};
use common::planning::{economy_actions, strategic_candidates};
use common::scenario::{
    UK_MAIN, add_air_wing, add_ground_unit, add_port_ship, at, front_bundle, hex_mut, make_sea,
    set_british_factories, set_ground_strength, set_peace, start,
};
use sim_core::{EconomyAction, ScenarioBundle};
use standard_ai::tuning::{MAX_UPKEEP_CANDIDATES, UPKEEP_STRENGTH_THRESHOLD_PERCENT};
use turn_engine::TurnEngine;

/// Builds a Britain at peace with capacity for far more upkeep than the planner may propose.
fn rich_peace() -> ScenarioBundle {
    let mut bundle = front_bundle(20, 5);
    set_peace(&mut bundle);
    set_british_factories(&mut bundle, 100);
    bundle
}

/// Names the forces that the plan reinforces or repairs, in order.
fn maintained_forces(engine: &TurnEngine) -> Vec<String> {
    economy_actions(&strategic_candidates(engine))
        .into_iter()
        .filter_map(|action| match action {
            EconomyAction::ReinforceGroundUnit { unit_id } => Some(unit_id.as_str()),
            EconomyAction::RepairPortShip { ship_id } => Some(ship_id.as_str()),
            EconomyAction::ReinforceAirWing { air_wing_id } => Some(air_wing_id.as_str()),
            _ => None,
        })
        .map(str::to_owned)
        .collect()
}

/// The order follows the strength and ignores the kind of force and its name.
#[test]
fn weak_forces_of_every_kind_are_restored_weakest_first() {
    let mut bundle = rich_peace();
    make_sea(&mut bundle, "channel", vec![at(1, 1)]);
    hex_mut(&mut bundle, at(0, 1)).port_level = 2;
    add_ground_unit(&mut bundle, "a_unit", INFANTRY, UK_MAIN, at(0, 0));
    add_ground_unit(&mut bundle, "b_unit", INFANTRY, UK_MAIN, at(1, 0));
    add_port_ship(&mut bundle, "c_ship", DESTROYER, UK_MAIN, at(0, 1));
    add_air_wing(&mut bundle, "d_wing", FIGHTER, UK_MAIN, at(0, 0));
    set_ground_strength(&mut bundle, "a_unit", 5_000);
    set_ground_strength(&mut bundle, "b_unit", 3_000);
    let placements = &mut bundle.oob;
    placements
        .port_ships
        .get_mut("c_ship")
        .expect("ship")
        .hp_bps = 2_000;
    placements
        .air_wings
        .get_mut("d_wing")
        .expect("wing")
        .strength_bps = 4_000;

    assert_eq!(
        maintained_forces(&start(bundle)),
        ["c_ship", "b_unit", "d_wing", "a_unit"]
    );
}

/// A unit exactly at the threshold is left alone; one just below it is reinforced.
#[test]
fn only_units_below_the_strength_threshold_are_reinforced() {
    let threshold_bps =
        u16::try_from(UPKEEP_STRENGTH_THRESHOLD_PERCENT * 100).expect("a share of full strength");
    let mut bundle = rich_peace();
    add_ground_unit(&mut bundle, "at_threshold", INFANTRY, UK_MAIN, at(0, 0));
    add_ground_unit(&mut bundle, "below", INFANTRY, UK_MAIN, at(1, 0));
    set_ground_strength(&mut bundle, "at_threshold", threshold_bps);
    set_ground_strength(&mut bundle, "below", threshold_bps - 1);

    assert_eq!(maintained_forces(&start(bundle)), ["below"]);
}

/// A weak unit that no supply reaches is not proposed, although it is the weakest.
#[test]
fn a_weak_unit_out_of_supply_is_not_reinforced() {
    let mut bundle = rich_peace();
    add_ground_unit(&mut bundle, "supplied", INFANTRY, UK_MAIN, at(1, 0));
    add_ground_unit(&mut bundle, "remote", INFANTRY, UK_MAIN, at(16, 4));
    set_ground_strength(&mut bundle, "supplied", 3_000);
    set_ground_strength(&mut bundle, "remote", 1_000);

    assert_eq!(maintained_forces(&start(bundle)), ["supplied"]);
}

/// More weak wings than the share of the rule leave exactly that many upkeep candidates.
#[test]
fn upkeep_stops_at_its_share_of_the_plan() {
    let mut bundle = rich_peace();
    for number in 0..MAX_UPKEEP_CANDIDATES + 4 {
        let wing = format!("wing_{number}");
        add_air_wing(&mut bundle, &wing, FIGHTER, UK_MAIN, at(0, 0));
        let placement = bundle.oob.air_wings.get_mut(wing.as_str()).expect("wing");
        placement.strength_bps = 2_000;
    }

    assert_eq!(
        maintained_forces(&start(bundle)).len(),
        MAX_UPKEEP_CANDIDATES
    );
}
