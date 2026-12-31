//! Convoy missions, raider and escort engagements, and route interdiction (design section 2.8;
//! G-6, INV-5, INV-7, INV-8).

mod common;

use common::actions::convoy_mission;
use common::exchange::{CONVOY_OPERATIONS, exchange, ship_loss};
use common::forces::{
    assign_convoy_mission, fuel, only_report, place_task_force, place_wing_on_mission, readiness,
    revealed_hexes, route_interdiction, set_owner, set_weather, ship_at_sea, task_force_state,
    wing_state,
};
use common::scenario::{DOVER, NORFOLK, POSEN, at, german_turn, slug, uk_turn, usa_enters_war};
use common::session::execute;
use fog_of_war::CombatDomain;
use naval_and_air_ops::{NavalAirOutcome, resolve_convoy_operations};
use sim_core::{
    ActiveAirDirectiveKind, ActiveConvoyMissionKind, ConvoyMissionKind, HexCoord, WeatherState,
    WorldState,
};

/// The route that the tests raid.
const RAIDED_ROUTE: &str = "convoy_uk_usa";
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
    let ship = format!("{task_force}_boat");
    place_task_force(
        world,
        task_force,
        "germany",
        sea_hex,
        &[(&ship, "submarine")],
    );
    assign_convoy_mission(
        world,
        task_force,
        RAIDED_ROUTE,
        ActiveConvoyMissionKind::Raid,
    );
}

/// Places a UK destroyer that escorts the raided route at `(5, 2)`.
fn place_escort(world: &mut WorldState) {
    place_task_force(world, "escort", "uk", at(5, 2), &[("frigate", "destroyer")]);
    assign_convoy_mission(
        world,
        "escort",
        RAIDED_ROUTE,
        ActiveConvoyMissionKind::Escort,
    );
}

/// Places a bomber wing that patrols the western sea zone.
fn place_patrol(world: &mut WorldState, wing: &str, owner: &str, airfield: HexCoord) {
    let patrol = ActiveAirDirectiveKind::ReconNavalPatrol;
    place_wing_on_mission(
        world,
        (wing, "bomber", owner, airfield),
        patrol,
        (at(8, 2), 1),
    );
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
    place_task_force(
        &mut world,
        "wolfpack",
        "germany",
        at(10, 2),
        &[("u_1", "submarine")],
    );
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

/// Checks that a spent Task Force may drop its mission for free.
#[test]
fn clearing_a_mission_is_free_and_keeps_readiness() {
    let mut world = world_with_active_routes();
    place_escort(&mut world);
    world
        .set_task_force_mp_and_acted(&slug("escort"), 3, true)
        .expect("spend the escort");
    let order = convoy_mission("escort", RAIDED_ROUTE, ConvoyMissionKind::Clear);
    let (after, _) = execute(&world, &order);
    assert_eq!(task_force_state(&after, "escort").convoy_mission, None);
    assert_eq!(
        (readiness(&after, "escort"), fuel(&after, "uk")),
        ((3, true), 100)
    );
}

/// Checks the engagement of raider and escort and the interdiction by the survivors.
#[test]
fn raider_and_escort_fight_before_interdiction_is_computed() {
    let mut world = world_with_active_routes();
    place_raider(&mut world, "wolfpack", at(10, 2));
    place_escort(&mut world);
    // Convoy draws use sequence 0 even when actions have advanced the counter.
    let at_sequence_zero = world.clone();
    world.advance_action_seq().expect("an earlier action");
    let outcome = resolve(&mut world);

    // Escort asw 30 on the submarine's 10; raider surface attack 40 on the destroyer's 20.
    let loss = |ship, totals| ship_loss(&at_sequence_zero, CONVOY_OPERATIONS, ship, totals);
    let raider = ship_at_sea(&world, "wolfpack", "wolfpack_boat");
    let escort = ship_at_sea(&world, "escort", "frigate");
    assert_eq!(
        raider.hp_bps,
        10_000 - loss("wolfpack_boat", exchange(30, 10))
    );
    assert_eq!(escort.hp_bps, 10_000 - loss("frigate", exchange(40, 20)));
    assert_eq!((raider.veterancy.get(), escort.veterancy.get()), (250, 250));

    // R = 40 x hp, E = max(20, 30) x hp, interdiction = 100 x R^2 / ((R + E) x 10_000).
    let raid_strength = 40 * u64::from(raider.hp_bps);
    let escort_strength = 30 * u64::from(escort.hp_bps);
    let total_strength = raid_strength + escort_strength;
    let expected = 100 * raid_strength * raid_strength / (total_strength * 10_000);
    assert_eq!(
        route_interdiction(&world, RAIDED_ROUTE).map(u64::from),
        Some(expected)
    );

    let report = only_report(&outcome.combat_reports, CombatDomain::Naval, at(10, 2));
    assert_eq!(
        (&report.attacker_side, &report.defender_side),
        (&slug("axis"), &slug("allies"))
    );
}

/// Checks that the report names the first raiding Task Force and that no hex is revealed.
#[test]
fn convoy_engagement_reports_the_first_raider_and_reveals_nothing() {
    let mut world = world_with_active_routes();
    place_raider(&mut world, "pack_b", at(10, 2));
    place_raider(&mut world, "pack_a", at(12, 2));
    place_escort(&mut world);
    let outcome = resolve(&mut world);
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(12, 2));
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
        ship_at_sea(&world, "wolfpack", "wolfpack_boat").hp_bps,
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
    place_patrol(&mut world, "condor_1", "germany", POSEN);
    place_patrol(&mut world, "coastal_1", "uk", DOVER);
    place_escort(&mut world);
    let outcome = resolve(&mut world);
    // R = 40, E = 30 + 40 on the escorted route: 100 x 1_600 / 110 = 1_454.5.
    assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(1_454));
    // R = 40, E = 40 on the other: 100 x 1_600 / 80 = 2_000.
    assert_eq!(route_interdiction(&world, OTHER_ROUTE), Some(2_000));
    assert_eq!(wing_state(&world, "condor_1").strength_bps, 10_000);
    assert_eq!(ship_at_sea(&world, "escort", "frigate").hp_bps, 10_000);
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that raiders which no longer meet their mission's rules do not count.
#[test]
fn raiders_out_of_place_do_not_count() {
    let mut sailed_away = world_with_active_routes();
    place_raider(&mut sailed_away, "wolfpack", at(20, 2));
    let mut grounded = world_with_active_routes();
    place_patrol(&mut grounded, "condor_1", "germany", POSEN);
    set_weather(&mut grounded, "inland", WeatherState::SnowBlizzard);
    for (label, mut world) in [("off the route", sailed_away), ("grounded", grounded)] {
        resolve(&mut world);
        assert_eq!(route_interdiction(&world, RAIDED_ROUTE), Some(0), "{label}");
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
        place_task_force(
            &mut world,
            "wolfpack",
            "germany",
            at(10, 2),
            &[("u_1", "submarine")],
        );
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
