//! Sea orders of `plan_theater`: escort and raid duties, who gets them, the way to a distant route
//! and the assembly of a task force (design §2.3.2, One owner per duty and Sea; goal G-4). The
//! names of the ship types do not tell the class.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{DESTROYER, SUBMARINE, TRANSPORT};
use common::planning::{orders_for, planner_input, turn_options};
use common::scenario::{
    UK_MAIN, add_city, add_port_ship, add_power, add_task_force, add_theater, at, front_bundle,
    give_hexes, hex_mut, link_sea_zones, make_sea, materials, rectangle, set_peace, slug, start,
};
use scenario_schema::NavalShipPlacement;
use sim_core::{
    BPS_SCALE, ConvoyMissionKind, ConvoyRouteDef, HexCoord, NavalAirAction, ScenarioBundle, ShipId,
    TurnAction, hex_distance,
};
use standard_ai::play_power_turn;
use standard_ai::tuning::CONVOY_RAID_REACH_DISTANCE;
use tactical_executor::{MAX_STRATEGIC_RADIUS_HEXES, NavalObjective, OperationalPosture};
use turn_engine::ReplayStep;

/// British port on the western sea.
const PLYMOUTH: HexCoord = at(2, 3);
/// Convoy route from the United States to Britain; it lies in the western sea only.
const ALLIED_ROUTE: &str = "allied_route";
/// Convoy route from Britain to the United States that some tests add to the western sea.
const RETURN_ROUTE: &str = "return_route";
/// Convoy route from Germany to Italy; it lies in the eastern sea only.
const AXIS_ROUTE: &str = "axis_route";

/// Builds a map of `width` by 8 hexes whose lower half is sea. The western and the eastern sea are
/// 8 columns wide each and do not touch: the middle sea lies between them. The United States and
/// Britain have a route in the western sea, Italy and Germany one in the eastern. No ship exists.
fn two_seas(width: u16) -> ScenarioBundle {
    let mut bundle = front_bundle(width, 8);
    let east = width - 8;
    make_sea(&mut bundle, "west_sea", rectangle(at(0, 4), at(7, 7)));
    make_sea(
        &mut bundle,
        "middle_sea",
        rectangle(at(8, 4), at(east - 1, 7)),
    );
    make_sea(
        &mut bundle,
        "east_sea",
        rectangle(at(east, 4), at(width - 1, 7)),
    );
    link_sea_zones(&mut bundle, "west_sea", "middle_sea");
    link_sea_zones(&mut bundle, "middle_sea", "east_sea");
    add_power(&mut bundle, "usa", "allies", at(6, 1), "Washington");
    add_theater(&mut bundle, "usa", "usa_main");
    add_power(&mut bundle, "italy", "axis", at(east + 2, 1), "Rome");
    add_theater(&mut bundle, "italy", "italy_main");
    add_port(&mut bundle, "uk", PLYMOUTH);
    add_port(&mut bundle, "usa", at(6, 3));
    add_port(&mut bundle, "italy", at(east + 2, 3));
    add_port(&mut bundle, "germany", at(width - 2, 3));
    add_route(
        &mut bundle,
        ALLIED_ROUTE,
        ["usa", "uk"],
        [at(6, 3), PLYMOUTH],
        "west_sea",
    );
    let axis_ports = [at(width - 2, 3), at(east + 2, 3)];
    add_route(
        &mut bundle,
        AXIS_ROUTE,
        ["germany", "italy"],
        axis_ports,
        "east_sea",
    );
    bundle
}

/// Builds the two seas with the own route only, so that no raid competes with the escort duty.
fn two_seas_without_hostile_route() -> ScenarioBundle {
    wide_seas_without_hostile_route(24)
}

/// Builds [`two_seas_without_hostile_route`] on a map of `width` columns.
fn wide_seas_without_hostile_route(width: u16) -> ScenarioBundle {
    let mut bundle = two_seas(width);
    bundle.economy.convoy_routes.remove(AXIS_ROUTE);
    bundle
}

/// Gives `owner` a supplied port at `hex`.
fn add_port(bundle: &mut ScenarioBundle, owner: &str, hex: HexCoord) {
    give_hexes(bundle, owner, vec![hex]);
    add_city(bundle, hex, &format!("Port {}", hex.x), 0);
    hex_mut(bundle, hex).port_level = 2;
}

/// Adds a convoy route from the first to the second power and port through one sea zone.
fn add_route(
    bundle: &mut ScenarioBundle,
    route: &str,
    [sender, receiver]: [&str; 2],
    [origin_port, dest_port]: [HexCoord; 2],
    sea_zone: &str,
) {
    let definition = ConvoyRouteDef {
        sender: slug(sender),
        receiver: slug(receiver),
        origin_port,
        dest_port,
        sea_zone_path: vec![slug(sea_zone)],
        materials: materials(&[("coal", 1)]),
        fuel: 0,
    };
    bundle.economy.convoy_routes.insert(slug(route), definition);
}

/// Plans the sea orders of every given theatre of Britain at war, in the order of the theatres.
fn sea_orders(bundle: ScenarioBundle, theaters: &[&str]) -> Vec<Vec<NavalObjective>> {
    let engine = start(bundle);
    let input = planner_input(&engine);
    theaters
        .iter()
        .map(|theater| {
            orders_for(&input, theater, OperationalPosture::Balanced, None)
                .plan
                .and_then(|plan| plan.naval)
                .map(|plan| plan.missions)
                .unwrap_or_default()
        })
        .collect()
}

/// Plans the sea orders of `uk_main`.
fn orders_of_uk_main(bundle: ScenarioBundle) -> Vec<NavalObjective> {
    sea_orders(bundle, &[UK_MAIN]).remove(0)
}

/// Builds the expected convoy mission of a task force.
fn convoy_mission(task_force: &str, route: &str, mission: ConvoyMissionKind) -> NavalObjective {
    NavalObjective::ConvoyMission {
        task_force_id: slug(task_force),
        route_id: slug(route),
        mission,
    }
}

/// An escort in the sea of the own route, or in the next sea one hex from it, escorts it in this turn;
/// a submarine in the sea of the hostile route raids it.
#[test]
fn task_forces_on_station_get_the_duty_of_their_class() {
    let cases = [
        (
            "escort",
            DESTROYER,
            at(4, 5),
            ALLIED_ROUTE,
            ConvoyMissionKind::Escort,
        ),
        (
            "escort beside the route",
            DESTROYER,
            at(8, 5),
            ALLIED_ROUTE,
            ConvoyMissionKind::Escort,
        ),
        (
            "raider",
            SUBMARINE,
            at(19, 5),
            AXIS_ROUTE,
            ConvoyMissionKind::Raid,
        ),
    ];
    for (case, ship_type, sea_hex, route, mission) in cases {
        let mut bundle = two_seas(24);
        add_task_force(&mut bundle, "fleet", ship_type, UK_MAIN, sea_hex);

        assert_eq!(
            orders_of_uk_main(bundle),
            [convoy_mission("fleet", route, mission)],
            "{case}"
        );
    }
}

/// Adds a second route from Britain to the United States through the western sea; its identifier
/// comes after [`ALLIED_ROUTE`].
fn add_return_route(bundle: &mut ScenarioBundle) {
    let ports = [PLYMOUTH, at(6, 3)];
    add_route(bundle, RETURN_ROUTE, ["uk", "usa"], ports, "west_sea");
}

/// Britain escorts the routes that it sends as well as those that it receives, in identifier order
/// and with one task force each.
#[test]
fn every_own_route_gets_one_escort_while_task_forces_last() {
    let escort = |task_force, route| convoy_mission(task_force, route, ConvoyMissionKind::Escort);
    let cases = [
        (
            "sent route",
            vec![RETURN_ROUTE],
            vec!["fleet_1"],
            vec![escort("fleet_1", RETURN_ROUTE)],
        ),
        (
            "two routes, one fleet",
            vec![ALLIED_ROUTE, RETURN_ROUTE],
            vec!["fleet_1"],
            vec![escort("fleet_1", ALLIED_ROUTE)],
        ),
        (
            "two routes, two fleets",
            vec![ALLIED_ROUTE, RETURN_ROUTE],
            vec!["fleet_1", "fleet_2"],
            vec![
                escort("fleet_1", ALLIED_ROUTE),
                escort("fleet_2", RETURN_ROUTE),
            ],
        ),
    ];
    for (case, routes, fleets, expected) in cases {
        let mut bundle = two_seas_without_hostile_route();
        add_return_route(&mut bundle);
        let all_routes = &mut bundle.economy.convoy_routes;
        all_routes.retain(|route, _| routes.contains(&route.as_str()));
        for fleet in fleets {
            add_task_force(&mut bundle, fleet, DESTROYER, UK_MAIN, at(4, 5));
        }

        let orders = orders_of_uk_main(bundle);

        assert_eq!(orders.len(), expected.len(), "{case}: {orders:?}");
        for mission in expected {
            assert!(orders.contains(&mission), "{case}: {orders:?}");
        }
    }
}

/// An escort on station gets its mission from the engine when the turn is played, and the executor
/// degrades nothing.
#[test]
fn a_played_turn_sets_the_convoy_mission() {
    let mut bundle = two_seas_without_hostile_route();
    add_task_force(&mut bundle, "fleet", DESTROYER, UK_MAIN, at(4, 5));

    let report = play_power_turn(&mut start(bundle), &turn_options()).expect("the turn is played");

    let escort = ReplayStep::Action(TurnAction::NavalAir {
        action: NavalAirAction::SetConvoyMission {
            task_force_id: slug("fleet"),
            route_id: slug(ALLIED_ROUTE),
            mission: ConvoyMissionKind::Escort,
        },
    });
    assert!(report.steps.contains(&escort), "{:?}", report.steps);
    assert_eq!(report.degraded_objectives, 0);
}

/// Of two escorts in different theatres only the one on the route gets the duty, although its
/// theatre and name come last.
#[test]
fn each_duty_has_one_owner_and_goes_to_the_nearest_task_force() {
    let mut bundle = two_seas_without_hostile_route();
    add_theater(&mut bundle, "uk", "uk_navy");
    add_task_force(&mut bundle, "a_far_fleet", DESTROYER, UK_MAIN, at(14, 7));
    add_task_force(&mut bundle, "b_near_fleet", DESTROYER, "uk_navy", at(4, 5));

    let orders = sea_orders(bundle, &[UK_MAIN, "uk_navy"]);

    let escort = convoy_mission("b_near_fleet", ALLIED_ROUTE, ConvoyMissionKind::Escort);
    assert_eq!(orders, [vec![], vec![escort]]);
}

/// The only task force at sea is far from the route, two seas away, and suitable ships lie in port:
/// the task force sails toward the route, to a hex that the executor can guide it to, and nothing is
/// assembled.
#[test]
fn a_distant_task_force_sails_to_its_route_before_any_is_assembled() {
    let start_hex = at(44, 6);
    let mut bundle = wide_seas_without_hostile_route(48);
    add_task_force(&mut bundle, "fleet", DESTROYER, UK_MAIN, start_hex);
    add_port_ship(&mut bundle, "reserve", DESTROYER, UK_MAIN, PLYMOUTH);

    let orders = orders_of_uk_main(bundle);

    let [
        NavalObjective::PatrolOrMove {
            task_force_id,
            target_hex,
        },
    ] = orders.as_slice()
    else {
        panic!("one order to sail: {orders:?}");
    };
    assert_eq!(*task_force_id, slug("fleet"));
    assert!(target_hex.y >= 4, "{target_hex:?} is a sea hex");
    assert!(
        target_hex.x < start_hex.x,
        "{target_hex:?} is nearer to the route"
    );
    assert!(
        hex_distance(*target_hex, start_hex) <= u32::from(MAX_STRATEGIC_RADIUS_HEXES),
        "{target_hex:?} is within the guidance distance"
    );
}

/// Returns the port, the ships and the sea hex of the only order, which assembles a task force.
fn only_assembly(orders: &[NavalObjective]) -> (HexCoord, &[ShipId], HexCoord) {
    match orders {
        [
            NavalObjective::AssembleFleet {
                port_hex,
                ship_ids,
                sea_hex,
                ..
            },
        ] => (*port_hex, ship_ids, *sea_hex),
        other => panic!("one order to assemble: {other:?}"),
    }
}

/// Without a task force at sea the suitable ships in port, and only these, form one.
#[test]
fn suitable_port_ships_are_assembled_when_no_task_force_is_at_sea() {
    let cases = [
        ("escort", vec![DESTROYER, TRANSPORT], "ship_0"),
        ("raider", vec![TRANSPORT, SUBMARINE], "ship_1"),
    ];
    for (case, ship_types, expected_ship) in cases {
        let mut bundle = two_seas(24);
        for (number, ship_type) in ship_types.into_iter().enumerate() {
            add_port_ship(
                &mut bundle,
                &format!("ship_{number}"),
                ship_type,
                UK_MAIN,
                PLYMOUTH,
            );
        }

        let orders = orders_of_uk_main(bundle);

        let (port_hex, ship_ids, sea_hex) = only_assembly(&orders);
        assert_eq!(port_hex, PLYMOUTH, "{case}");
        assert_eq!(ship_ids, [slug(expected_ship)], "{case}");
        assert_eq!(hex_distance(sea_hex, PLYMOUTH), 1, "{case}");
    }
}

/// With escorts in two ports the one nearest to the route assembles the task force, although the
/// ship in the other port has the lower identifier.
#[test]
fn the_port_nearest_to_the_route_assembles_the_task_force() {
    let mut bundle = two_seas_without_hostile_route();
    let far_port = at(14, 3);
    add_port(&mut bundle, "uk", far_port);
    add_port_ship(&mut bundle, "a_far_ship", DESTROYER, UK_MAIN, far_port);
    add_port_ship(&mut bundle, "b_near_ship", DESTROYER, UK_MAIN, PLYMOUTH);

    let orders = orders_of_uk_main(bundle);

    let (_, ship_ids, _) = only_assembly(&orders);
    assert_eq!(ship_ids, [slug("b_near_ship")]);
}

/// Port ships of two theatres: one theatre assembles the escort and the other stays idle.
#[test]
fn one_theatre_assembles_the_task_force_of_a_duty() {
    let mut bundle = two_seas_without_hostile_route();
    add_theater(&mut bundle, "uk", "uk_navy");
    add_port_ship(&mut bundle, "main_ship", DESTROYER, UK_MAIN, PLYMOUTH);
    add_port_ship(&mut bundle, "navy_ship", DESTROYER, "uk_navy", PLYMOUTH);

    let orders = sea_orders(bundle, &[UK_MAIN, "uk_navy"]).concat();

    assert_eq!(orders.len(), 1, "{orders:?}");
    assert!(matches!(orders[0], NavalObjective::AssembleFleet { .. }));
}

/// A task force on a lake cannot reach the route, so it gets no duty and does not keep the ships
/// in port from forming one.
#[test]
fn a_task_force_without_a_sea_route_gets_no_duty() {
    let mut bundle = two_seas_without_hostile_route();
    make_sea(&mut bundle, "lake", vec![at(10, 1)]);
    add_task_force(&mut bundle, "lake_fleet", DESTROYER, UK_MAIN, at(10, 1));
    add_port_ship(&mut bundle, "reserve", DESTROYER, UK_MAIN, PLYMOUTH);

    let orders = orders_of_uk_main(bundle);

    let (_, ship_ids, _) = only_assembly(&orders);
    assert_eq!(ship_ids, [slug("reserve")]);
}

/// On a wide map a submarine raids the hostile route from exactly the raid reach and not from one hex
/// farther, whether it is at sea or in port.
#[test]
fn a_hostile_route_is_raided_only_up_to_the_raid_reach() {
    let limit = CONVOY_RAID_REACH_DISTANCE;
    for (case, is_in_port, submarine_hex, distance) in [
        ("at sea, at the limit", false, at(16, 5), limit),
        ("at sea, one hex beyond", false, at(15, 5), limit + 1),
        ("in port, at the limit", true, at(16, 3), limit),
        ("in port, one hex beyond", true, at(15, 3), limit + 1),
    ] {
        let route_sea = rectangle(at(40, 4), at(47, 7)).into_iter();
        let nearest = route_sea.map(|hex| hex_distance(submarine_hex, hex)).min();
        assert_eq!(nearest, Some(distance), "fixture: {case}");
        let mut bundle = two_seas(48);
        if is_in_port {
            add_port(&mut bundle, "uk", submarine_hex);
            add_port_ship(&mut bundle, "raider", SUBMARINE, UK_MAIN, submarine_hex);
        } else {
            add_task_force(&mut bundle, "raider", SUBMARINE, UK_MAIN, submarine_hex);
        }

        let orders = orders_of_uk_main(bundle);

        assert_eq!(!orders.is_empty(), distance == limit, "{case}: {orders:?}");
    }
}

/// A transport is neither an escort nor a raider, in port or on station in the sea of a route.
#[test]
fn an_unsuitable_ship_gets_no_duty() {
    let mut in_port = two_seas(24);
    add_port_ship(&mut in_port, "transport", TRANSPORT, UK_MAIN, PLYMOUTH);
    let mut at_sea = two_seas(24);
    add_task_force(&mut at_sea, "transports", TRANSPORT, UK_MAIN, at(4, 5));

    for (case, bundle) in [("in port", in_port), ("at sea", at_sea)] {
        assert_eq!(orders_of_uk_main(bundle), [], "{case}");
    }
}

/// A task force of transports only is not free for the escort duty, so it does not keep the
/// destroyer in port from forming one.
#[test]
fn transports_at_sea_do_not_stop_the_assembly_of_an_escort() {
    let mut bundle = two_seas_without_hostile_route();
    add_task_force(&mut bundle, "transports", TRANSPORT, UK_MAIN, at(4, 5));
    add_port_ship(&mut bundle, "reserve", DESTROYER, UK_MAIN, PLYMOUTH);

    let orders = orders_of_uk_main(bundle);

    let (_, ship_ids, _) = only_assembly(&orders);
    assert_eq!(ship_ids, [slug("reserve")]);
}

/// One destroyer makes a task force fit to escort, although the transport beside it comes first.
#[test]
fn one_suitable_ship_is_enough_for_a_duty() {
    let mut bundle = two_seas_without_hostile_route();
    add_task_force(&mut bundle, "fleet", DESTROYER, UK_MAIN, at(4, 5));
    let transport = NavalShipPlacement {
        unit_type_id: slug(TRANSPORT),
        hp_bps: BPS_SCALE,
    };
    let fleet = bundle.oob.task_forces.get_mut("fleet").expect("fixture");
    fleet.ships.insert(slug("a_transport"), transport);
    let first_ship = fleet.ships.first_key_value().expect("fixture").0;
    assert_eq!(first_ship.as_str(), "a_transport", "fixture");

    assert_eq!(
        orders_of_uk_main(bundle),
        [convoy_mission(
            "fleet",
            ALLIED_ROUTE,
            ConvoyMissionKind::Escort
        )]
    );
}

/// At peace task forces stay where they are and ships stay in port.
#[test]
fn a_power_at_peace_gives_no_sea_orders() {
    let mut bundle = two_seas(24);
    add_task_force(&mut bundle, "fleet", DESTROYER, UK_MAIN, at(4, 5));
    add_port_ship(&mut bundle, "reserve", SUBMARINE, UK_MAIN, PLYMOUTH);
    set_peace(&mut bundle);

    assert_eq!(orders_of_uk_main(bundle), []);
}
