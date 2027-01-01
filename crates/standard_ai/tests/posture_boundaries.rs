//! Where one posture ends and the next begins: the strength ratio, the reach by land and the forces
//! that count (design §2.3.2, Reach and strength ratio; goal G-4). Cases far from every limit are in
//! `directives.rs`.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::catalog::{ARMOR, INFANTRY};
use common::planning::{directives, planner_input};
use common::scenario::{
    UK_MAIN, add_ground_unit, add_theater, at, duel, give_hexes, make_sea, rectangle,
    set_ground_strength, slug, start,
};
use sim_core::{BPS_SCALE, HexCoord, ScenarioBundle, hex_distance};
use standard_ai::tuning::{
    BALANCED_STRENGTH_RATIO_PERCENT, ENEMY_STRENGTH_DISTANCE, LAND_REACH_DISTANCE,
    OFFENSIVE_STRENGTH_RATIO_PERCENT,
};
use tactical_executor::OperationalPosture;

/// Column of Berlin in [`duel`].
const BERLIN_COLUMN: u32 = 15;
/// Strength of the German unit in the cases about a ratio.
const GERMAN_BPS: u16 = 5_000;

/// Returns the hex in the row of Berlin that is `distance` hexes away from it.
fn before_berlin(distance: u32) -> HexCoord {
    at(
        u16::try_from(BERLIN_COLUMN - distance).expect("a hex of the map"),
        0,
    )
}

/// Returns the strength that stands in the given ratio to [`GERMAN_BPS`].
fn strength_at_ratio(percent: u32) -> u16 {
    u16::try_from(u32::from(GERMAN_BPS) * percent / 100).expect("at most full strength")
}

/// Puts a British unit of `british_bps` near a German one of the same type.
fn duel_of(british_bps: u16) -> ScenarioBundle {
    duel(before_berlin(3), british_bps, Some(GERMAN_BPS))
}

/// Puts a British unit at the given distance from the undefended Berlin.
fn berlin_at(distance: u32) -> ScenarioBundle {
    duel(before_berlin(distance), BPS_SCALE, None)
}

/// Puts a British unit five hexes from the undefended Berlin behind a bay that leaves one way around:
/// the land route is one hex longer than the reach, the straight distance is not.
fn berlin_behind_a_bay() -> ScenarioBundle {
    let (unit_hex, only_passage, berlin) = (before_berlin(5), at(13, 3), before_berlin(0));
    let route_length = hex_distance(unit_hex, only_passage) + hex_distance(only_passage, berlin);
    assert_eq!(route_length, LAND_REACH_DISTANCE + 1, "fixture");
    assert!(
        hex_distance(unit_hex, berlin) <= LAND_REACH_DISTANCE,
        "fixture"
    );
    let mut bundle = berlin_at(5);
    make_sea(&mut bundle, "bay", rectangle(at(13, 0), at(13, 2)));
    bundle
}

/// Gives the theatre, in an equal duel, a second unit on a hex that the sea surrounds.
fn duel_with_cut_off_unit() -> ScenarioBundle {
    let mut bundle = duel_of(GERMAN_BPS);
    make_sea(&mut bundle, "moat", vec![at(0, 2), at(1, 2), at(1, 3)]);
    add_ground_unit(&mut bundle, "islander", INFANTRY, UK_MAIN, at(0, 3));
    bundle
}

/// Puts a stronger German unit in Berlin at the given distance from the theatre's only unit, which
/// has another hostile hex in reach. A unit of a second theatre sees the German one.
fn distant_enemy(distance: u32) -> ScenarioBundle {
    let unit_hex = before_berlin(distance);
    let mut bundle = duel(unit_hex, GERMAN_BPS, Some(BPS_SCALE));
    give_hexes(&mut bundle, "germany", vec![at(unit_hex.x + 1, 3)]);
    add_theater(&mut bundle, "uk", "uk_observers");
    add_ground_unit(&mut bundle, "observer", INFANTRY, "uk_observers", at(13, 1));
    let spotted_units = planner_input(&start(bundle.clone()))
        .view
        .spotted_ground_units
        .len();
    assert_eq!(
        spotted_units, 1,
        "fixture: only its distance can leave it out"
    );
    bundle
}

/// Gives one side of a duel of equal strengths a unit type that fights four times as well.
fn duel_with_armor(armored_unit: &str) -> ScenarioBundle {
    let mut bundle = duel_of(GERMAN_BPS);
    let armor = bundle.unit_types.ground.get_mut(ARMOR);
    let armor = armor.expect("fixture: the unit type exists");
    armor.soft_attack *= 4;
    armor.hard_attack *= 4;
    armor.defense *= 4;
    let unit = bundle.oob.ground_units.get_mut(armored_unit);
    unit.expect("fixture: the unit exists").unit_type_id = slug(ARMOR);
    set_ground_strength(&mut bundle, armored_unit, GERMAN_BPS);
    bundle
}

/// Each limit belongs to the posture that the table of §2.3.2 says, and only the forces that the
/// rule names are counted. Both sides of a ratio case use one unit type, so that the case does not
/// depend on how combat values are weighted.
#[test]
fn posture_changes_exactly_at_the_limits_of_the_table() {
    use OperationalPosture::{Balanced, Defensive, Offensive};
    let offensive_bps = strength_at_ratio(OFFENSIVE_STRENGTH_RATIO_PERCENT);
    let balanced_bps = strength_at_ratio(BALANCED_STRENGTH_RATIO_PERCENT);
    let (reach, sight) = (LAND_REACH_DISTANCE, ENEMY_STRENGTH_DISTANCE);
    let cases = [
        ("offensive ratio", duel_of(offensive_bps), Offensive),
        ("just below it", duel_of(offensive_bps - 1), Balanced),
        ("balanced ratio", duel_of(balanced_bps), Balanced),
        ("just below it", duel_of(balanced_bps - 1), Defensive),
        ("hostile hex at the reach", berlin_at(reach), Offensive),
        ("one hex beyond it", berlin_at(reach + 1), Balanced),
        ("longer way by land", berlin_behind_a_bay(), Balanced),
        ("cut-off unit", duel_with_cut_off_unit(), Balanced),
        ("enemy at the distance", distant_enemy(sight), Defensive),
        ("one hex beyond it", distant_enemy(sight + 1), Offensive),
        ("better British type", duel_with_armor("british"), Offensive),
        ("better German type", duel_with_armor("german"), Defensive),
    ];
    for (number, (case, bundle, expected)) in cases.into_iter().enumerate() {
        let posture = directives(&start(bundle)).theater_directives[0].posture;
        assert_eq!(posture, expected, "case {number}: {case}");
    }
}
