//! Expiry of missions and air interdiction between turns (design sections 2.2.2 and 2.2.3; G-8,
//! INV-8).

mod common;

use common::actions::air_mission;
use common::forces::{
    air_interdiction, capitulate, place_convoy_force, place_wing, place_wing_on_mission, readiness,
    route_interdiction, set_owner, task_force_state, wing_state,
};
use common::scenario::{
    GERMAN_BEACH, ISLAND, KIEL, LONDON, NORFOLK, POSEN, RAIDED_ROUTE, UK_BEACH, at, hex, slug,
    uk_turn, usa_enters_war,
};
use common::session::execute;
use naval_and_air_ops::{
    NavalAirOutcome, expire_air_interdiction, expire_power_missions, resolve_convoy_operations,
};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind, PlayableSide, WorldState,
};

/// Gives `owner` a wing on patrol from London and a Task Force on the UK's convoy route.
fn place_forces_on_missions(world: &mut WorldState, owner: &str, mission: ActiveConvoyMissionKind) {
    let wing = format!("{owner}_wing");
    let task_force = format!("{owner}_fleet");
    let patrol = ActiveAirDirectiveKind::ReconNavalPatrol;
    place_wing_on_mission(
        world,
        (&wing, "bomber", owner, LONDON),
        patrol,
        (at(8, 2), 1),
    );
    place_convoy_force(world, (&task_force, owner, "destroyer"), at(5, 2), mission);
}

/// Returns whether the wing and the Task Force of `owner` still have missions.
fn has_missions(world: &WorldState, owner: &str) -> (bool, bool) {
    let wing = wing_state(world, &format!("{owner}_wing"));
    let task_force = task_force_state(world, &format!("{owner}_fleet"));
    (
        wing.directive.is_some(),
        task_force.convoy_mission.is_some(),
    )
}

/// Checks that missions of a power and its minor nation expire, and an ally's do not.
#[test]
fn missions_expire_for_the_power_and_its_minor_nations() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    for owner in ["uk", "canada", "usa"] {
        place_forces_on_missions(&mut world, owner, ActiveConvoyMissionKind::Escort);
    }
    expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
    assert_eq!(has_missions(&world, "uk"), (false, false));
    assert_eq!(has_missions(&world, "canada"), (false, false));
    assert_eq!(has_missions(&world, "usa"), (true, true));
}

/// Checks that missions of a capitulated minor nation expire with those of its controlling power.
#[test]
fn missions_of_a_capitulated_minor_nation_expire() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    place_forces_on_missions(&mut world, "canada", ActiveConvoyMissionKind::Escort);
    capitulate(&mut world, "canada");
    expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
    assert_eq!(has_missions(&world, "canada"), (false, false));
}

/// Checks that expiry neither restores nor spends readiness.
#[test]
fn expiry_keeps_readiness() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    place_forces_on_missions(&mut world, "uk", ActiveConvoyMissionKind::Escort);
    world
        .set_task_force_mp_and_acted(&slug("uk_fleet"), 2, true)
        .expect("spend the fleet");
    let directive = wing_state(&world, "uk_wing").directive.clone();
    world
        .set_air_wing_directive(&slug("uk_wing"), directive, true)
        .expect("spend the wing");
    expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
    assert_eq!(readiness(&world, "uk_fleet"), (2, true));
    assert!(wing_state(&world, "uk_wing").has_acted);
}

/// Starts the UK turn just after Germany capitulated and its missions expired. Finland's fleet
/// raided a convoy route and its fighters covered `(20, 2)`.
fn world_after_german_capitulation() -> WorldState {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    place_forces_on_missions(&mut world, "finland", ActiveConvoyMissionKind::Raid);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    let fighters = ("finnish_fighters", "fighter", "finland", POSEN);
    place_wing_on_mission(&mut world, fighters, cover, (at(20, 2), 2));
    capitulate(&mut world, "germany");
    expire_power_missions(&mut world, &slug("germany")).expect("missions expire");
    world
}

/// Checks that the minor nation of a capitulated power loses its missions.
#[test]
fn capitulation_ends_the_missions_of_minor_nations() {
    let world = world_after_german_capitulation();
    assert_eq!(has_missions(&world, "finland"), (false, false));
    assert_eq!(wing_state(&world, "finnish_fighters").directive, None);
}

/// Checks that such a minor nation no longer raids convoys.
#[test]
fn minor_nation_of_a_capitulated_power_does_not_raid() {
    let mut world = world_after_german_capitulation();
    let outcome = resolve_convoy_operations(&mut world).expect("convoy operations resolve");
    assert_eq!(outcome, NavalAirOutcome::default());
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(0));
}

/// Checks that such a minor nation no longer intercepts.
#[test]
fn minor_nation_of_a_capitulated_power_does_not_intercept() {
    let mut world = world_after_german_capitulation();
    place_wing(&mut world, "bomber_1", "bomber", "uk", LONDON);
    let patrol = air_mission("bomber_1", AirDirectiveKind::ReconNavalPatrol, at(20, 2), 1);
    let (after, _) = execute(&world, &patrol);
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, 10_000);
}

/// Checks that a side's new half keeps interdiction on its own land and ends it elsewhere.
#[test]
fn interdiction_expires_outside_the_starting_side() {
    let mut world = uk_turn();
    set_owner(&mut world, KIEL, "canada");
    capitulate(&mut world, "canada");
    let expected = [
        ("own land", UK_BEACH, 30),
        ("pre-war ally", NORFOLK, 30),
        ("enemy land", GERMAN_BEACH, 0),
        ("unowned land", ISLAND, 0),
        ("capitulated ally", KIEL, 0),
    ];
    for (_, land_hex, _) in expected {
        world
            .set_hex_air_interdiction(hex(land_hex), 30)
            .expect("set interdiction");
    }
    expire_air_interdiction(&mut world, PlayableSide::Allies).expect("interdiction expires");
    for (label, land_hex, interdiction) in expected {
        assert_eq!(air_interdiction(&world, land_hex), interdiction, "{label}");
    }
}
