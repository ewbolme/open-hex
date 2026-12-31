//! Forces of a capitulated nation take no part in support, interception or convoy operations while
//! their missions are still set (design section 2.3.1 rule 6; G-5, G-6, INV-5).

mod common;

use common::actions::air_mission;
use common::exchange::{AIR_COMBAT, exchange, wing_loss};
use common::forces::{
    assign_convoy_mission, capitulate, place_task_force, place_wing, place_wing_on_mission,
    route_interdiction, wing_state,
};
use common::scenario::{DOVER, GERMAN_BEACH, KIEL, POSEN, at, hex, uk_turn, usa_enters_war};
use common::session::execute;
use naval_and_air_ops::{
    NavalAirOutcome, resolve_convoy_operations, resolve_ground_attack_support,
};
use sim_core::{ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirDirectiveKind, WorldState};

/// The route that raiders and escorts meet on.
const ROUTE: &str = "convoy_uk_usa";

/// Places a one-ship Task Force in the western sea zone with a mission on the route.
fn place_convoy_force(
    world: &mut WorldState,
    owner: &str,
    ship_type: &str,
    mission: ActiveConvoyMissionKind,
) {
    let task_force = format!("{owner}_fleet");
    let ship = format!("{owner}_ship");
    place_task_force(world, &task_force, owner, at(10, 2), &[(&ship, ship_type)]);
    assign_convoy_mission(world, &task_force, ROUTE, mission);
}

/// Checks that raiders and escorts of a capitulated minor nation neither fight nor count. Germany's
/// submarine alone gives 100 x 40 = 4_000.
#[test]
fn inactive_convoy_forces_do_not_count() {
    let patrol = ActiveAirDirectiveKind::ReconNavalPatrol;
    let sector = (at(8, 2), 1);
    let mut raided = uk_turn();
    usa_enters_war(&mut raided);
    let mut finnish_raider = raided.clone();
    let raid = ActiveConvoyMissionKind::Raid;
    place_convoy_force(&mut finnish_raider, "finland", "submarine", raid);
    let mut finnish_patrol = raided.clone();
    let finnish_wing = ("finnish_wing", "bomber", "finland", POSEN);
    place_wing_on_mission(&mut finnish_patrol, finnish_wing, patrol, sector);

    place_convoy_force(&mut raided, "germany", "submarine", raid);
    let mut canadian_escort = raided.clone();
    let escort = ActiveConvoyMissionKind::Escort;
    place_convoy_force(&mut canadian_escort, "canada", "destroyer", escort);
    let mut canadian_patrol = raided;
    let canadian_wing = ("canadian_wing", "bomber", "canada", DOVER);
    place_wing_on_mission(&mut canadian_patrol, canadian_wing, patrol, sector);
    for (label, nation, mut world, expected) in [
        ("raider", "finland", finnish_raider, 0),
        ("raiding wing", "finland", finnish_patrol, 0),
        ("escort", "canada", canadian_escort, 4_000),
        ("escorting wing", "canada", canadian_patrol, 4_000),
    ] {
        capitulate(&mut world, nation);
        let outcome = resolve_convoy_operations(&mut world).expect("convoy operations resolve");
        assert_eq!(route_interdiction(&world, ROUTE), Some(expected), "{label}");
        assert_eq!(outcome, NavalAirOutcome::default(), "{label}");
    }
}

/// Checks that a capitulated minor nation gives neither close air support nor bombardment.
#[test]
fn inactive_forces_do_not_support_a_ground_attack() {
    let mut air_support = uk_turn();
    let bomber = ("canadian_wing", "bomber", "canada", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(&mut air_support, bomber, mission, (GERMAN_BEACH, 0));
    let mut bombardment = uk_turn();
    let ships = [("warspite", "battleship")];
    place_task_force(&mut bombardment, "gunline", "canada", at(26, 3), &ships);
    for (label, mut world) in [("wing", air_support), ("fleet", bombardment)] {
        capitulate(&mut world, "canada");
        resolve_ground_attack_support(&mut world, hex(GERMAN_BEACH)).expect("support resolves");
        assert_eq!(world.turn_meta().combat_support, None, "{label}");
    }
}

/// Checks that a capitulated minor nation's fighters neither intercept nor escort.
#[test]
fn inactive_fighters_do_not_fight() {
    let mut world = uk_turn();
    place_wing(&mut world, "bomber_1", "bomber", "uk", DOVER);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    for (wing, owner, airfield) in [
        ("jagd_1", "germany", KIEL),
        ("finnish_wing", "finland", KIEL),
        ("canadian_wing", "canada", DOVER),
    ] {
        let fighter = (wing, "fighter", owner, airfield);
        place_wing_on_mission(&mut world, fighter, cover, (GERMAN_BEACH, 1));
    }
    capitulate(&mut world, "finland");
    capitulate(&mut world, "canada");
    let bombing = AirDirectiveKind::StrategicBombing;
    let (after, _) = execute(&world, &air_mission("bomber_1", bombing, GERMAN_BEACH, 0));

    // Germany's fighter alone, air attack 30, on the bomber alone, defense 20.
    let loss = wing_loss(&world, AIR_COMBAT, "bomber_1", exchange(30, 20));
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, 10_000 - loss);
    for wing in ["finnish_wing", "canadian_wing"] {
        assert_eq!(wing_state(&after, wing), wing_state(&world, wing), "{wing}");
    }
}
