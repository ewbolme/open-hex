//! Convoy missions, raider and escort engagements, and route interdiction (design section 2.8;
//! G-6, INV-5, INV-7, INV-8).

mod common;

use common::actions::convoy_mission;
use common::exchange::{CONVOY_OPERATIONS, exchange, ship_loss};
use common::forces::{
    assign_convoy_mission, fuel, only_report, place_convoy_force, place_german_submarine,
    place_task_force, place_wing_on_mission, readiness, revealed_hexes, route_interdiction,
    set_owner, set_ship_hp_and_experience, set_weather, ship_at_sea, task_force_state, wing_state,
};
use common::scenario::{
    DOVER, NORFOLK, POSEN, RAIDED_ROUTE, at, german_turn, slug, uk_turn, usa_enters_war,
};
use common::session::execute;
use fog_of_war::CombatDomain;
use naval_and_air_ops::{NavalAirOutcome, resolve_convoy_operations};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, ConvoyMissionKind, HexCoord, WeatherState,
    WorldState,
};

/// The other route through the same sea zone.
const OTHER_ROUTE: &str = "convoy_usa_uk";

/// Starts the UK turn with both routes active.
fn world_with_active_routes() -> WorldState {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    world
}

/// Places a German submarine group that raids the raided route.
fn place_raider(world: &mut WorldState, task_force: &str, sea_hex: HexCoord) {
    let force = (task_force, "germany", "submarine");
    place_convoy_force(world, force, sea_hex, ActiveConvoyMissionKind::Raid);
}

/// Places a UK Task Force of one ship that escorts the raided route.
fn place_escort(world: &mut WorldState, ship_type: &str, sea_hex: HexCoord) {
    let force = ("escort", "uk", ship_type);
    place_convoy_force(world, force, sea_hex, ActiveConvoyMissionKind::Escort);
}

/// Places a bomber wing that patrols every hex within one of `target`.
fn place_patrol(
    world: &mut WorldState,
    (wing, owner, airfield): (&str, &str, HexCoord),
    target: HexCoord,
) {
    let bomber = (wing, "bomber", owner, airfield);
    let patrol = ActiveAirDirectiveKind::ReconNavalPatrol;
    place_wing_on_mission(world, bomber, patrol, (target, 1));
}

/// Resolves convoy operations and checks that ships and units are conserved (INV-4).
fn resolve(world: &mut WorldState) -> NavalAirOutcome {
    let outcome = resolve_convoy_operations(world).expect("convoy operations resolve");
    world.verify_cinv6().expect("ships and units are conserved");
    outcome
}

/// Checks the price and effect of taking a convoy mission.
#[test]
fn convoy_mission_is_stored_and_spends_the_task_force() {
    let mut world = german_turn();
    usa_enters_war(&mut world);
    place_german_submarine(&mut world, at(10, 2));
    let order = convoy_mission("wolfpack", RAIDED_ROUTE, ConvoyMissionKind::Raid);
    let (after, _) = execute(&world, &order);
    let mission = task_force_state(&after, "wolfpack")
        .convoy_mission
        .clone()
        .expect("a mission");
    assert_eq!(mission.mission, ActiveConvoyMissionKind::Raid);
    assert_eq!(mission.route_id, slug(RAIDED_ROUTE));
    assert_eq!(readiness(&after, "wolfpack"), (0, true));
    // Like an attack: ceil(2 / 2) = 1 fuel.
    assert_eq!(fuel(&after, "germany"), 99);
}

/// Checks that dropping a mission is free and leaves a rested Task Force rested and a spent one
/// spent.
#[test]
fn clearing_a_mission_is_free_and_keeps_readiness() {
    for has_acted in [false, true] {
        let mut world = world_with_active_routes();
        place_escort(&mut world, "destroyer", at(5, 2));
        world
            .set_task_force_mp_and_acted(&slug("escort"), 3, has_acted)
            .expect("set the escort's readiness");
        let order = convoy_mission("escort", RAIDED_ROUTE, ConvoyMissionKind::Clear);
        let (after, _) = execute(&world, &order);
        assert_eq!(task_force_state(&after, "escort").convoy_mission, None);
        assert_eq!(readiness(&after, "escort"), (3, has_acted));
        assert_eq!(fuel(&after, "uk"), 100);
    }
}

/// Starts the UK turn with a German submarine raiding the route that one UK ship escorts.
fn world_with_escorted_raid(escort_type: &str) -> WorldState {
    let mut world = world_with_active_routes();
    place_raider(&mut world, "wolfpack", at(10, 2));
    place_escort(&mut world, escort_type, at(5, 2));
    world
}

/// Computes interdiction as `100 x R^2 / ((R + E) x 10_000)` from both strengths.
fn expected_interdiction(raid_strength: u64, escort_strength: u64) -> Option<u16> {
    let total_strength = raid_strength + escort_strength;
    let interdiction = 100 * raid_strength * raid_strength / (total_strength * 10_000);
    Some(u16::try_from(interdiction).expect("interdiction fits u16"))
}

/// Checks the losses and experience of an engagement, whose draws use sequence `0` even when
/// actions have advanced the counter.
#[test]
fn raider_and_escort_fight_one_engagement() {
    let mut world = world_with_escorted_raid("destroyer");
    let at_sequence_zero = world.clone();
    world.advance_action_seq().expect("an earlier action");
    resolve(&mut world);

    // Escort asw 30 on the submarine's 10; raider surface attack 40 on the destroyer's 20.
    let loss = |ship, totals| ship_loss(&at_sequence_zero, CONVOY_OPERATIONS, ship, totals);
    let raider = ship_at_sea(&world, "wolfpack", "wolfpack_ship");
    let escort = ship_at_sea(&world, "escort", "escort_ship");
    let raider_loss = loss("wolfpack_ship", exchange(30, 10));
    assert_eq!(raider.hp_bps, 10_000 - raider_loss);
    assert_eq!(
        escort.hp_bps,
        10_000 - loss("escort_ship", exchange(40, 20))
    );
    assert_eq!((raider.veterancy.get(), escort.veterancy.get()), (250, 250));
}

/// Checks that interdiction counts what survives, with the better of an escort's surface attack
/// and asw: 30 asw for a destroyer and 60 surface attack for a battleship.
#[test]
fn interdiction_is_computed_from_the_survivors() {
    for (escort_type, escort_value) in [("destroyer", 30), ("battleship", 60)] {
        let mut world = world_with_escorted_raid(escort_type);
        resolve(&mut world);
        let raider = ship_at_sea(&world, "wolfpack", "wolfpack_ship");
        let escort = ship_at_sea(&world, "escort", "escort_ship");
        assert!(escort.hp_bps < 10_000, "{escort_type} was hit");
        let expected = expected_interdiction(
            40 * u64::from(raider.hp_bps),
            escort_value * u64::from(escort.hp_bps),
        );
        assert_eq!(
            route_interdiction(&world, RAIDED_ROUTE),
            expected,
            "{escort_type}"
        );
    }
}

/// Checks that a raider sunk by the escort leaves no interdiction.
#[test]
fn sunk_raider_causes_no_interdiction() {
    let mut world = world_with_escorted_raid("destroyer");
    // Attack 30 x 10_000 on durability 10 x 2_000 reaches the limit of 8_000, more than the 2_000
    // left. Counting the strength before the fight would give about 170.
    set_ship_hp_and_experience(&mut world, "wolfpack", "wolfpack_ship", 2_000, 0);
    resolve(&mut world);
    assert!(!world.entities().task_forces.contains_key("wolfpack"));
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(0));
}

/// Checks that the report makes the raiders the attacker and names the first Task Force's hex.
#[test]
fn convoy_report_names_the_first_raider_as_attacker() {
    let mut world = world_with_active_routes();
    place_raider(&mut world, "pack_b", at(10, 2));
    place_raider(&mut world, "pack_a", at(12, 2));
    place_escort(&mut world, "destroyer", at(5, 2));
    let outcome = resolve(&mut world);
    let report = only_report(&outcome.combat_reports, CombatDomain::Naval, at(12, 2));
    assert_eq!(
        (&report.attacker_side, &report.defender_side),
        (&slug("axis"), &slug("allies"))
    );
}

/// Checks that an engagement adds no hex to either side's visibility.
#[test]
fn convoy_engagement_reveals_no_hex() {
    let mut world = world_with_escorted_raid("destroyer");
    resolve(&mut world);
    assert_eq!(revealed_hexes(&world, "allies"), []);
    assert_eq!(revealed_hexes(&world, "axis"), []);
}

/// Checks that every route is overwritten on every call (INV-8).
#[test]
fn unescorted_raid_overwrites_every_route() {
    let mut world = world_with_active_routes();
    place_raider(&mut world, "wolfpack", at(10, 2));
    for route in [RAIDED_ROUTE, OTHER_ROUTE] {
        world
            .set_convoy_interdiction_bps(&slug(route), 5_000)
            .expect("old value");
    }
    let outcome = resolve(&mut world);
    // Without escorts the formula is 100 x 40 = 4_000.
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(4_000));
    assert_eq!(route_interdiction(&world, OTHER_ROUTE), Some(0));
    assert_eq!(
        ship_at_sea(&world, "wolfpack", "wolfpack_ship").hp_bps,
        10_000
    );
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that interdiction stops at `8_000` (INV-7).
#[test]
fn interdiction_is_limited() {
    let mut world = world_with_active_routes();
    for task_force in ["pack_a", "pack_b", "pack_c"] {
        place_raider(&mut world, task_force, at(10, 2));
    }
    resolve(&mut world);
    // Three submarines would give 100 x 120 = 12_000.
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(8_000));
}

/// Checks that patrol wings count on every route through their target zone and take no losses.
#[test]
fn patrol_wings_raid_and_escort_every_route_in_their_zone() {
    let mut world = world_with_active_routes();
    place_patrol(&mut world, ("condor_1", "germany", POSEN), at(8, 2));
    place_patrol(&mut world, ("coastal_1", "uk", DOVER), at(8, 2));
    place_escort(&mut world, "destroyer", at(5, 2));
    let outcome = resolve(&mut world);
    // R = 40, E = 30 + 40 on the escorted route: 100 x 1_600 / 110 = 1_454.5.
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(1_454));
    // R = 40, E = 40 on the other: 100 x 1_600 / 80 = 2_000.
    assert_eq!(route_interdiction(&world, OTHER_ROUTE), Some(2_000));
    assert_eq!(wing_state(&world, "condor_1").strength_bps, 10_000);
    assert_eq!(ship_at_sea(&world, "escort", "escort_ship").hp_bps, 10_000);
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that raiders and escorts which no longer meet their mission's rules do not count: an
/// absent raider leaves 0, and an absent escort leaves the submarine's 100 x 40 = 4_000.
#[test]
fn forces_out_of_place_do_not_count() {
    let raided = || {
        let mut world = world_with_active_routes();
        place_raider(&mut world, "wolfpack", at(10, 2));
        world
    };
    let mut distant_raider = world_with_active_routes();
    place_raider(&mut distant_raider, "wolfpack", at(20, 2));
    let mut grounded_raider = world_with_active_routes();
    place_patrol(
        &mut grounded_raider,
        ("condor_1", "germany", POSEN),
        at(8, 2),
    );
    set_weather(&mut grounded_raider, "inland", WeatherState::SnowBlizzard);
    let mut distant_escort = raided();
    place_escort(&mut distant_escort, "destroyer", at(20, 2));
    let mut grounded_escort = raided();
    place_patrol(&mut grounded_escort, ("coastal_1", "uk", DOVER), at(8, 2));
    set_weather(&mut grounded_escort, "west", WeatherState::SnowBlizzard);
    for (label, mut world, expected) in [
        ("raider off the route", distant_raider, 0),
        ("raiding wing in a storm", grounded_raider, 0),
        ("escort off the route", distant_escort, 4_000),
        ("escorting wing in a storm", grounded_escort, 4_000),
    ] {
        let outcome = resolve(&mut world);
        assert_eq!(
            route_interdiction(&world, RAIDED_ROUTE),
            Some(expected),
            "{label}"
        );
        assert_eq!(outcome, NavalAirOutcome::default(), "{label}");
    }
}

/// Checks that a patrol wing counts by its target hex. The route's zone ends at column 14, so the
/// sector around `(15, 2)` reaches into it while the target does not.
#[test]
fn patrol_wings_targeting_another_zone_do_not_count() {
    for target in [at(20, 2), at(15, 2)] {
        let mut raided = world_with_active_routes();
        place_patrol(&mut raided, ("condor_1", "germany", POSEN), target);
        resolve(&mut raided);
        let interdiction = route_interdiction(&raided, RAIDED_ROUTE);
        assert_eq!(interdiction, Some(0), "raiding wing at {target:?}");

        let mut escorted = world_with_active_routes();
        place_raider(&mut escorted, "wolfpack", at(10, 2));
        place_patrol(&mut escorted, ("coastal_1", "uk", DOVER), target);
        resolve(&mut escorted);
        // The submarine alone gives 100 x 40 = 4_000.
        let interdiction = route_interdiction(&escorted, RAIDED_ROUTE);
        assert_eq!(interdiction, Some(4_000), "escorting wing at {target:?}");
    }
}

/// Checks that a route with a pre-war end or a captured port sees no engagement (INV-5).
#[test]
fn inactive_route_has_no_engagement_and_no_interdiction() {
    let captured_port = |port| {
        let mut world = world_with_active_routes();
        set_owner(&mut world, port, "germany");
        world
    };
    for (label, mut world) in [
        ("pre-war USA", uk_turn()),
        ("captured origin", captured_port(DOVER)),
        ("captured destination", captured_port(NORFOLK)),
    ] {
        place_german_submarine(&mut world, at(10, 2));
        place_task_force(
            &mut world,
            "escort",
            "uk",
            at(5, 2),
            &[("frigate", "destroyer")],
        );
        for route in [RAIDED_ROUTE, OTHER_ROUTE] {
            assign_convoy_mission(&mut world, "wolfpack", route, ActiveConvoyMissionKind::Raid);
            assign_convoy_mission(&mut world, "escort", route, ActiveConvoyMissionKind::Escort);
            let outcome = resolve(&mut world);
            assert_eq!(
                route_interdiction(&world, route),
                Some(0),
                "{label}, {route}"
            );
            assert_eq!(outcome, NavalAirOutcome::default(), "{label}, {route}");
        }
    }
}
