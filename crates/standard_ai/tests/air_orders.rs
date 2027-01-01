//! Air orders of `plan_theater`: one order per wing by its class and situation (design §2.3.2,
//! Air; goal G-4). The names of the wing types do not tell the class.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{
    FIGHTER, INFANTRY, NAVAL_PATROL, STRATEGIC_BOMBER, TACTICAL_BOMBER, WING_RANGE,
};
use common::planning::{directive, orders_for, planner_input, theater_orders, turn_options};
use common::scenario::{
    UK_MAIN, add_air_wing, add_city, add_ground_unit, add_theater, at, front_bundle, give_hexes,
    hex_mut, set_peace, start,
};
use sim_core::{AirDirectiveKind, HexCoord, ScenarioBundle, hex_distance};
use standard_ai::{TheaterOrders, plan_theater, play_power_turn};
use tactical_executor::{AirWingObjective, OperationalPosture};

/// Hex of the German capital and only capture target unless a test adds another.
const BERLIN: HexCoord = at(23, 0);
/// Airfield in range of Berlin.
const FRONT_AIRFIELD: HexCoord = at(18, 0);
/// Airfield far out of range of Berlin.
const HOME_AIRFIELD: HexCoord = at(0, 0);
/// Most air directives in one plan, a cap of the tactical executor.
const MAX_DIRECTIVES: usize = 128;

/// Builds a front whose one British ground unit has Berlin in reach, without any wing.
fn front_before_berlin() -> ScenarioBundle {
    let mut bundle = front_bundle(24, 4);
    add_ground_unit(&mut bundle, "attacker", INFANTRY, UK_MAIN, at(20, 0));
    bundle
}

/// Adds a British airfield that is in supply because it has a city.
fn add_supplied_airfield(bundle: &mut ScenarioBundle, hex: HexCoord) {
    add_city(bundle, hex, &format!("Field {}", hex.x), 0);
    hex_mut(bundle, hex).airfield_level = 1;
}

/// Lists the air orders of a theatre, in order.
fn air_objectives(orders: &TheaterOrders) -> Vec<AirWingObjective> {
    orders
        .plan
        .iter()
        .filter_map(|bundle| bundle.air.as_ref())
        .flat_map(|plan| plan.directives.iter().cloned())
        .collect()
}

/// Returns the order of the only wing of `uk_main`.
fn order_of_only_wing(bundle: ScenarioBundle) -> AirWingObjective {
    let orders = theater_orders(&start(bundle), UK_MAIN, OperationalPosture::Offensive);
    let [order] = air_objectives(&orders)
        .try_into()
        .expect("the wing has exactly one order");
    order
}

/// Where the wing of a case finds itself.
#[derive(Debug, Clone, Copy)]
enum Situation {
    /// Berlin is in range of the base.
    TargetInRange,
    /// Berlin is out of range and airfields on the way are in ferry range.
    HopAvailable,
    /// Berlin is out of range and the base is the only airfield.
    Neither,
}

/// What the rule table asks of the wing of a case.
#[derive(Debug, Clone, Copy)]
enum ExpectedOrder {
    /// Fly `kind` around the hex from the base.
    Fly(AirDirectiveKind, HexCoord),
    /// Rebase to the airfield.
    Hop(HexCoord),
    /// Stand down at the base.
    StandDown,
}

/// Places one wing of `wing_type` in the given situation. A hop has three airfields to choose
/// from: two in supply, and a third that is closest to Berlin but out of supply.
fn wing_in(situation: Situation, wing_type: &str) -> ScenarioBundle {
    let mut bundle = front_before_berlin();
    let base = match situation {
        Situation::TargetInRange => {
            add_supplied_airfield(&mut bundle, FRONT_AIRFIELD);
            FRONT_AIRFIELD
        }
        Situation::HopAvailable => {
            add_supplied_airfield(&mut bundle, at(6, 0));
            add_supplied_airfield(&mut bundle, at(9, 0));
            hex_mut(&mut bundle, at(17, 0)).airfield_level = 1;
            HOME_AIRFIELD
        }
        Situation::Neither => HOME_AIRFIELD,
    };
    add_air_wing(&mut bundle, "wing", wing_type, UK_MAIN, base);
    bundle
}

/// Every cell of the rule table: four wing classes in three situations.
#[test]
fn each_wing_class_follows_the_rule_table() {
    use AirDirectiveKind::{AirSuperiority, CloseAirSupport, ReconNavalPatrol, StrategicBombing};
    use ExpectedOrder::{Fly, Hop, StandDown};
    use Situation::{HopAvailable, Neither, TargetInRange};
    let hop = Hop(at(9, 0));
    let cases = [
        (FIGHTER, TargetInRange, Fly(AirSuperiority, BERLIN)),
        (FIGHTER, HopAvailable, hop),
        (FIGHTER, Neither, Fly(AirSuperiority, HOME_AIRFIELD)),
        (TACTICAL_BOMBER, TargetInRange, Fly(CloseAirSupport, BERLIN)),
        (TACTICAL_BOMBER, HopAvailable, hop),
        (TACTICAL_BOMBER, Neither, StandDown),
        (
            STRATEGIC_BOMBER,
            TargetInRange,
            Fly(StrategicBombing, BERLIN),
        ),
        (STRATEGIC_BOMBER, HopAvailable, hop),
        (STRATEGIC_BOMBER, Neither, StandDown),
        (
            NAVAL_PATROL,
            TargetInRange,
            Fly(ReconNavalPatrol, FRONT_AIRFIELD),
        ),
        (
            NAVAL_PATROL,
            HopAvailable,
            Fly(ReconNavalPatrol, HOME_AIRFIELD),
        ),
        (NAVAL_PATROL, Neither, Fly(ReconNavalPatrol, HOME_AIRFIELD)),
    ];
    for (wing_type, situation, expected) in cases {
        let order = order_of_only_wing(wing_in(situation, wing_type));
        let case = format!("{wing_type} {situation:?}: {order:?}");
        match expected {
            Fly(kind, target) => {
                assert_eq!(
                    (order.directive, order.target_hex),
                    (kind, target),
                    "{case}"
                );
                assert_eq!(order.rebase_to_airfield, None, "{case}");
            }
            Hop(airfield) => assert_eq!(order.rebase_to_airfield, Some(airfield), "{case}"),
            StandDown => {
                assert_eq!(order.directive, AirDirectiveKind::StandDown, "{case}");
                assert_eq!(order.rebase_to_airfield, None, "{case}");
            }
        }
    }
}

/// A power at peace stands down wings of every class, although Berlin is in range.
#[test]
fn every_wing_stands_down_at_peace() {
    for wing_type in [FIGHTER, TACTICAL_BOMBER, STRATEGIC_BOMBER, NAVAL_PATROL] {
        let mut bundle = wing_in(Situation::TargetInRange, wing_type);
        set_peace(&mut bundle);
        let order = order_of_only_wing(bundle);
        assert_eq!(order.directive, AirDirectiveKind::StandDown, "{wing_type}");
        assert_eq!(order.rebase_to_airfield, None, "{wing_type}");
    }
}

/// An airfield beyond the ferry range is no hop, even if it is nearer to the target.
#[test]
fn a_hop_stays_within_the_ferry_range() {
    let mut bundle = front_before_berlin();
    let too_far = at(19, 0);
    assert!(hex_distance(HOME_AIRFIELD, too_far) > 3 * WING_RANGE);
    add_supplied_airfield(&mut bundle, at(6, 0));
    add_supplied_airfield(&mut bundle, too_far);
    add_air_wing(&mut bundle, "wing", FIGHTER, UK_MAIN, HOME_AIRFIELD);

    assert_eq!(
        order_of_only_wing(bundle).rebase_to_airfield,
        Some(at(6, 0))
    );
}

/// An airfield that is farther from the target than the base is no hop.
#[test]
fn a_wing_never_rebases_away_from_its_target() {
    let mut bundle = front_before_berlin();
    let base = at(12, 0);
    add_supplied_airfield(&mut bundle, base);
    add_supplied_airfield(&mut bundle, at(6, 0));
    add_air_wing(&mut bundle, "wing", FIGHTER, UK_MAIN, base);

    let order = order_of_only_wing(bundle);

    assert_eq!(order.rebase_to_airfield, None);
    assert_eq!(order.target_hex, base);
}

/// Places a strategic bomber in range of Berlin that sees as far as it flies, and takes the factories
/// of Berlin away unless `berlin_has_factories`.
fn bomber_before_berlin(berlin_has_factories: bool) -> ScenarioBundle {
    let mut bundle = wing_in(Situation::TargetInRange, STRATEGIC_BOMBER);
    let bomber_type = bundle.unit_types.air.get_mut(STRATEGIC_BOMBER);
    bomber_type.expect("fixture: bomber type").sensor_range = WING_RANGE as u8;
    if !berlin_has_factories {
        let berlin = hex_mut(&mut bundle, BERLIN);
        berlin.civilian_factories = 0;
        berlin.military_factories = 0;
    }
    bundle
}

/// Gives Germany a hex with factories in range of [`FRONT_AIRFIELD`].
fn add_german_works(bundle: &mut ScenarioBundle, hex: HexCoord) {
    assert!(hex_distance(FRONT_AIRFIELD, hex) <= WING_RANGE, "fixture");
    give_hexes(bundle, "germany", vec![hex]);
    hex_mut(bundle, hex).military_factories = 5;
}

/// Without a hostile factory in range the bombers interdict around the capture target.
#[test]
fn strategic_bombers_interdict_when_no_factory_is_in_range() {
    let order = order_of_only_wing(bomber_before_berlin(false));

    assert_eq!(order.directive, AirDirectiveKind::Interdiction);
    assert_eq!(order.target_hex, BERLIN);
}

/// The bombers attack the nearest hostile factories in range, whether or not that hex is the
/// capture target and even where the power has none.
#[test]
fn strategic_bombers_bomb_the_nearest_factories() {
    let mut elsewhere = bomber_before_berlin(false);
    add_german_works(&mut elsewhere, at(23, 3));
    let mut two_sites = bomber_before_berlin(true);
    add_german_works(&mut two_sites, at(22, 2));
    let mut no_capture_target = bomber_before_berlin(true);
    no_capture_target.oob.ground_units.clear();

    for (case, bundle, expected_target) in [
        ("factories beside the capture target", elsewhere, at(23, 3)),
        ("two factory hexes", two_sites, at(22, 2)),
        ("no capture target", no_capture_target, BERLIN),
    ] {
        let order = order_of_only_wing(bundle);
        assert_eq!(
            order.directive,
            AirDirectiveKind::StrategicBombing,
            "{case}"
        );
        assert_eq!(order.target_hex, expected_target, "{case}");
    }
}

/// A wing without a target stays at its base, although an airfield is in ferry range.
#[test]
fn a_wing_without_a_target_does_not_rebase() {
    let mut bundle = wing_in(Situation::HopAvailable, FIGHTER);
    bundle.oob.ground_units.clear();

    let order = order_of_only_wing(bundle);

    assert_eq!(order.rebase_to_airfield, None);
    assert_eq!(order.target_hex, HOME_AIRFIELD);
}

/// The national focus is the target only in a theatre without ground units; without a focus such
/// a theatre takes the power's nearest capture target. Both targets are in range in every case.
#[test]
fn only_a_theatre_without_ground_units_follows_the_national_focus() {
    let second_target = at(23, 3);
    let cases = [
        (
            "air theatre with focus",
            "uk_air",
            Some(second_target),
            second_target,
        ),
        ("air theatre without focus", "uk_air", None, BERLIN),
        (
            "ground theatre with focus",
            UK_MAIN,
            Some(second_target),
            BERLIN,
        ),
    ];
    for (case, theater, national_focus, expected_target) in cases {
        let mut bundle = front_before_berlin();
        give_hexes(&mut bundle, "germany", vec![second_target]);
        add_theater(&mut bundle, "uk", "uk_air");
        add_supplied_airfield(&mut bundle, FRONT_AIRFIELD);
        add_air_wing(&mut bundle, "wing", FIGHTER, theater, FRONT_AIRFIELD);
        assert!(hex_distance(FRONT_AIRFIELD, second_target) <= WING_RANGE);
        let engine = start(bundle);

        let orders = orders_for(
            &planner_input(&engine),
            theater,
            OperationalPosture::Offensive,
            national_focus,
        );

        let targets: Vec<HexCoord> = air_objectives(&orders)
            .iter()
            .map(|order| order.target_hex)
            .collect();
        assert_eq!(targets, [expected_target], "{case}");
    }
}

/// Builds a theatre with two wings more than one plan may order.
fn crowded_airfield() -> ScenarioBundle {
    let mut bundle = front_before_berlin();
    add_supplied_airfield(&mut bundle, FRONT_AIRFIELD);
    for number in 0..MAX_DIRECTIVES + 2 {
        let wing = format!("wing_{number:03}");
        add_air_wing(&mut bundle, &wing, FIGHTER, UK_MAIN, FRONT_AIRFIELD);
    }
    bundle
}

/// The wings with the lowest identifiers get the orders that the cap allows.
#[test]
fn wings_are_ordered_by_identifier_up_to_the_cap() {
    let engine = start(crowded_airfield());
    let attack = directive(UK_MAIN, OperationalPosture::Offensive);

    let orders = plan_theater(&planner_input(&engine), &attack, None).expect("orders");

    let ordered: Vec<String> = air_objectives(&orders)
        .iter()
        .map(|order| order.air_wing_id.as_str().to_owned())
        .collect();
    let expected: Vec<String> = (0..MAX_DIRECTIVES)
        .map(|number| format!("wing_{number:03}"))
        .collect();
    assert_eq!(ordered, expected);
}

/// The turn player reports the wings that got no order.
#[test]
fn wings_beyond_the_cap_are_counted_in_the_report() {
    let mut engine = start(crowded_airfield());

    let report = play_power_turn(&mut engine, &turn_options()).expect("the turn is played");

    assert_eq!(report.units_without_orders, 2);
}
