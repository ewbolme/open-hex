//! The Victory check on a pack and objectives broken in one respect (goal G-5, design §2.5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::{
    PackFault, assert_faults_are_found, assert_names_item, city, collapse_axis, edit_hex, major,
    released_pack,
};
use europe_atlantic_harness::{
    AuthoringCheck, AuthoringFailure, HarnessLists, run_authoring_check,
};

/// Runs the Victory check with one more Axis objective than the release has.
fn failures_with_objective(place: &str) -> Vec<AuthoringFailure> {
    let mut lists = HarnessLists::release();
    lists.axis_objectives.insert(place.to_owned());
    run_authoring_check(AuthoringCheck::Victory, &released_pack(), &lists)
}

/// Checks that the release has objectives, each of them a city the Axis does not own.
#[test]
fn axis_objectives_are_cities_that_the_axis_does_not_own() {
    let pack = released_pack();
    let objectives = HarnessLists::release().axis_objectives;
    assert!(!objectives.is_empty(), "the Axis has objectives");
    let axis_owners = [Some(major("germany")), Some(major("italy"))];
    for place in objectives {
        let (_, hex) = city(&pack, &place);
        assert!(!axis_owners.contains(&hex.initial_owner), "{place}");
    }
}

/// Checks that an objective the Axis already holds is named.
#[test]
fn victory_check_names_an_objective_that_the_axis_already_owns() {
    let failures = failures_with_objective("Berlin");
    assert_names_item(&failures, AuthoringCheck::Victory, "Berlin", "an Axis city");
}

/// Checks that an objective that is not on the map is named.
#[test]
fn victory_check_names_an_objective_that_is_not_on_the_map() {
    let failures = failures_with_objective("Atlantis");
    assert_names_item(
        &failures,
        AuthoringCheck::Victory,
        "Atlantis",
        "no such city",
    );
}

/// Checks that the Axis must be able to win on points: here the USA alone outweighs the map.
#[test]
fn victory_check_fails_when_the_objectives_cannot_outweigh_the_allies() {
    let mut pack = released_pack();
    let (washington, _) = city(&pack, "Washington");
    edit_hex(&mut pack, washington, |hex| hex.victory_points = 60_000);
    let mut lists = HarnessLists::release();
    lists.axis_objectives.remove("Washington");
    let failures = run_authoring_check(AuthoringCheck::Victory, &pack, &lists);
    assert_names_item(
        &failures,
        AuthoringCheck::Victory,
        "victory points",
        "the Axis cannot win on points",
    );
}

/// Checks that a start position in which one side has already won is refused.
#[test]
fn victory_check_names_the_side_that_has_already_won() {
    let faults: [PackFault; 1] = [("an Axis without morale", |pack| {
        collapse_axis(pack);
        "allies".to_owned()
    })];
    assert_faults_are_found(AuthoringCheck::Victory, &faults);
}
