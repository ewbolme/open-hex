//! Execution rules shared by every action: fuel payment and orders to minor nations' forces (design
//! sections 2.1 and 2.3.1; G-2, INV-3).

mod common;

use common::actions::sail;
use common::forces::{capitulate, fuel, place_task_force, task_force_state};
use common::scenario::{at, hex, slug, uk_turn};
use common::session::{assert_rejected, execute, unchanged};
use fog_of_war::ValidationErrorCode::UnknownVisibleEntity;
use sim_core::WorldState;

/// Starts the UK turn with the destroyer Task Force `squadron` of `owner` at `(3, 2)`.
fn world_with_squadron_of(owner: &str) -> WorldState {
    let mut world = uk_turn();
    let ships = [("frigate", "destroyer")];
    place_task_force(&mut world, "squadron", owner, at(3, 2), &ships);
    world
}

/// Checks that paying for an action changes the active power's fuel and nothing else in any
/// stockpile.
#[test]
fn payment_changes_only_the_active_powers_fuel() {
    let mut world = world_with_squadron_of("uk");
    let mut stockpile = world.economy().stockpiles["uk"].clone();
    stockpile.materials.insert(slug("steel"), 40);
    world
        .set_power_economy(&slug("uk"), stockpile)
        .expect("store steel");
    let (after, _) = execute(&world, &sail("squadron", &[at(4, 2)]));

    let mut expected = world.economy().stockpiles.clone();
    // One step costs ceil(3 x 1 / 6) = 1.
    expected.get_mut("uk").expect("the UK's stockpile").fuel -= 1;
    assert_eq!(after.economy().stockpiles, expected);
}

/// Checks that the controlling power moves a minor nation's fleet and pays for it.
#[test]
fn minor_nations_fleet_sails_on_the_controlling_powers_fuel() {
    let world = world_with_squadron_of("canada");
    let (after, _) = execute(&world, &sail("squadron", &[at(4, 2)]));
    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(4, 2)));
    assert_eq!(fuel(&after, "uk"), 99);
}

/// Checks that a capitulated minor nation's fleet, which its side no longer sees as its own, takes
/// no orders.
#[test]
fn capitulated_minor_nations_fleet_is_refused() {
    let mut world = world_with_squadron_of("canada");
    capitulate(&mut world, "canada");
    let order = sail("squadron", &[at(4, 2)]);
    let case = (
        "capitulated owner",
        unchanged as fn(&mut WorldState),
        order,
        UnknownVisibleEntity,
    );
    assert_rejected(&world, vec![case]);
}
