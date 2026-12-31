//! Preconditions of the engine entry points and their behavior after a victory (design section
//! 2.2.2; INV-3).

mod common;

use common::actions::sail;
use common::forces::{
    air_interdiction, capitulate, dock_ship, leave_stale_support, place_task_force,
    place_wing_on_mission, set_owner, wing_state,
};
use common::scenario::{
    DANZIG, DOVER, GERMAN_BEACH, KIEL, UK_BEACH, at, hex, nation, slug, uk_turn,
};
use common::session::assert_precondition_failure;
use naval_and_air_ops::{
    clear_ground_attack_support, execute_naval_air_action, expire_air_interdiction,
    expire_power_missions, reconcile_captured_facility, resolve_convoy_operations,
    resolve_ground_attack_support,
};
use sim_core::{ActiveAirDirectiveKind, HexId, PlayableSide, WorldState};

/// Starts the UK turn with a rested destroyer Task Force that could sail.
fn world_with_fleet() -> WorldState {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "uk_fleet",
        "uk",
        at(3, 2),
        &[("frigate", "destroyer")],
    );
    world
}

/// Checks the entry points that a declared victor closes.
#[test]
fn victory_closes_actions_support_and_convoys() {
    let mut world = world_with_fleet();
    world.set_victor(PlayableSide::Allies).expect("set victor");
    assert_precondition_failure("action", world.clone(), |world| {
        execute_naval_air_action(world, &sail("uk_fleet", &[at(4, 2)]))
    });
    assert_precondition_failure("support", world.clone(), |world| {
        resolve_ground_attack_support(world, hex(GERMAN_BEACH))
    });
    assert_precondition_failure("convoys", world, resolve_convoy_operations);
}

/// Checks that clean-up functions still do their work after a victory.
#[test]
fn victory_leaves_clean_up_functions_working() {
    let mut world = uk_turn();
    leave_stale_support(&mut world);
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(&mut world, bomber, mission, (GERMAN_BEACH, 0));
    world
        .set_hex_air_interdiction(hex(UK_BEACH), 30)
        .expect("set interdiction");
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    set_owner(&mut world, KIEL, "uk");
    world.set_victor(PlayableSide::Allies).expect("set victor");

    clear_ground_attack_support(&mut world);
    expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
    expire_air_interdiction(&mut world, PlayableSide::Axis).expect("interdiction expires");
    reconcile_captured_facility(&mut world, hex(KIEL), &nation("uk")).expect("Kiel is evacuated");
    assert_eq!(world.turn_meta().combat_support, None);
    assert_eq!(wing_state(&world, "bomber_1").directive, None);
    assert_eq!(air_interdiction(&world, UK_BEACH), 0);
    assert_eq!(world.entities().port_ships["z_1"].port_hex, hex(DANZIG));
}

/// Checks that a capitulated active power can neither act nor get support.
#[test]
fn capitulated_active_power_is_refused() {
    let mut world = world_with_fleet();
    capitulate(&mut world, "uk");
    assert_precondition_failure("action", world.clone(), |world| {
        execute_naval_air_action(world, &sail("uk_fleet", &[at(4, 2)]))
    });
    assert_precondition_failure("support", world, |world| {
        resolve_ground_attack_support(world, hex(GERMAN_BEACH))
    });
}

/// Checks the hex and power arguments of the engine entry points.
#[test]
fn invalid_engine_arguments_are_refused() {
    let owner = nation("germany");
    for (label, invalid_hex) in [("sea", hex(at(10, 2))), ("off the map", HexId(9_999))] {
        assert_precondition_failure(label, uk_turn(), |world| {
            resolve_ground_attack_support(world, invalid_hex)
        });
        assert_precondition_failure(label, uk_turn(), |world| {
            reconcile_captured_facility(world, invalid_hex, &owner)
        });
    }
    assert_precondition_failure("unknown power", uk_turn(), |world| {
        expire_power_missions(world, &slug("atlantis"))
    });
}
