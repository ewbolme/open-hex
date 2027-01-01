//! Refit candidates of `plan_strategic_turn` (design §2.3.1 rule 6, goal G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{economy_actions, strategic_candidates};
use common::scenario::{
    FIGHTER, GERMANY_MAIN, INFANTRY, UK_MAIN, add_air_wing, add_city, add_ground_unit,
    add_tech_track, at, front_bundle, outdate_forces, set_british_factories, slug, start,
    unlock_british_tier,
};
use sim_core::{EconomyAction, RefitEntityRef, ScenarioBundle};
use standard_ai::tuning::MAX_REFIT_CANDIDATES;
use turn_engine::TurnEngine;

/// Builds a Britain at war that has unlocked a new tier of the equipment of its infantry and
/// fighters, with a city at `(10, 0)` that supplies the front before Berlin at `(11, 0)`.
fn modern_britain() -> ScenarioBundle {
    let mut bundle = front_bundle(12, 4);
    set_british_factories(&mut bundle, 50);
    add_city(&mut bundle, at(9, 0), "York", 0);
    add_tech_track(&mut bundle, "equipment", 1);
    unlock_british_tier(&mut bundle, "equipment", 1);
    let catalogue = &mut bundle.unit_types;
    catalogue
        .ground
        .get_mut(INFANTRY)
        .expect("infantry")
        .tech_track = Some(slug("equipment"));
    catalogue.air.get_mut(FIGHTER).expect("fighter").tech_track = Some(slug("equipment"));
    bundle
}

/// Names the forces that the plan refits, in name order.
fn refitted_forces(engine: &TurnEngine) -> Vec<String> {
    let candidates = strategic_candidates(engine);
    let mut forces: Vec<String> = economy_actions(&candidates)
        .into_iter()
        .filter_map(|action| match action {
            EconomyAction::RefitEntity { target } => Some(match target {
                RefitEntityRef::GroundUnit { id } => id.as_str().to_owned(),
                RefitEntityRef::PortShip { id } => id.as_str().to_owned(),
                RefitEntityRef::AirWing { id } => id.as_str().to_owned(),
            }),
            _ => None,
        })
        .collect();
    forces.sort();
    forces
}

/// A unit and a wing with the older tier are refitted.
#[test]
fn outdated_forces_in_supply_are_refitted() {
    let mut bundle = modern_britain();
    add_ground_unit(&mut bundle, "unit", INFANTRY, UK_MAIN, at(1, 0));
    add_air_wing(&mut bundle, "wing", FIGHTER, UK_MAIN, at(0, 0));

    assert_eq!(
        refitted_forces(&outdate_forces(&start(bundle))),
        ["unit", "wing"]
    );
}

/// Of four outdated units only the one in supply and away from the enemy is refitted; an up-to-date
/// unit would not be, which the other test files see as a plan without refits.
#[test]
fn outdated_units_out_of_supply_or_beside_an_enemy_are_not_refitted() {
    let mut bundle = modern_britain();
    add_ground_unit(&mut bundle, "safe", INFANTRY, UK_MAIN, at(1, 0));
    add_ground_unit(&mut bundle, "beside_enemy", INFANTRY, UK_MAIN, at(10, 0));
    add_ground_unit(&mut bundle, "german", INFANTRY, GERMANY_MAIN, at(11, 0));
    add_ground_unit(&mut bundle, "remote", INFANTRY, UK_MAIN, at(5, 3));

    assert_eq!(refitted_forces(&outdate_forces(&start(bundle))), ["safe"]);
}

/// More outdated wings than the share of the rule leave exactly that many refits.
#[test]
fn refits_stop_at_their_share_of_the_plan() {
    let mut bundle = modern_britain();
    for number in 0..MAX_REFIT_CANDIDATES + 3 {
        add_air_wing(
            &mut bundle,
            &format!("wing_{number}"),
            FIGHTER,
            UK_MAIN,
            at(0, 0),
        );
    }

    assert_eq!(
        refitted_forces(&outdate_forces(&start(bundle))).len(),
        MAX_REFIT_CANDIDATES
    );
}
