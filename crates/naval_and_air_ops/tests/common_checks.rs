//! Validation rules shared by every action: ownership, readiness, bounds and hidden information
//! (design sections 2.3.1 and 2.3.2; G-1, INV-2, INV-3).

mod common;

use common::actions::{
    air_mission, assault, convoy_mission, disband, disembark, embark, naval_attack, rebase, sail,
};
use common::forces::{
    place_embarked_unit, place_german_destroyer, place_landing_force, place_task_force, place_unit,
    place_wing, place_wing_on_mission, set_fuel,
};
use common::scenario::{
    BERLIN, DOVER, GERMAN_BEACH, KIEL, LONDON, UK_BEACH, at, slug, uk_turn, usa_enters_war,
};
use common::session::{RejectionCase, assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode;
use sim_core::{
    ActiveAirDirectiveKind, AirDirectiveKind, ConvoyMissionKind, NavalAirAction, WorldState,
};

/// Starts the UK turn with a transport group, a wing and marines ashore and afloat, all owned by
/// `owner` and named after it.
fn world_with_forces_of(owner: &str) -> WorldState {
    let mut world = uk_turn();
    let task_force = format!("{owner}_fleet");
    place_task_force(
        &mut world,
        &task_force,
        owner,
        at(3, 2),
        &[("lander", "transport")],
    );
    place_wing(
        &mut world,
        &format!("{owner}_wing"),
        "fighter",
        owner,
        LONDON,
    );
    place_embarked_unit(&mut world, &format!("{owner}_afloat"), owner, &task_force);
    place_unit(&mut world, &format!("{owner}_ashore"), owner, UK_BEACH);
    world
}

/// Lists the three landing actions for the units ashore and afloat of `owner`.
fn landing_actions(owner: &str) -> Vec<(&'static str, NavalAirAction)> {
    let fleet = format!("{owner}_fleet");
    let afloat = format!("{owner}_afloat");
    vec![
        ("embark", embark(&format!("{owner}_ashore"), &fleet)),
        ("disembark", disembark(&afloat, &fleet, UK_BEACH)),
        ("assault", assault(&afloat, &fleet, UK_BEACH)),
    ]
}

/// Lists one otherwise plausible action of each kind but assembly for the forces of `owner`.
fn one_action_of_each_kind(owner: &str) -> Vec<(&'static str, NavalAirAction)> {
    let fleet = format!("{owner}_fleet");
    let wing = format!("{owner}_wing");
    let escort = ConvoyMissionKind::Escort;
    let cover = AirDirectiveKind::AirSuperiority;
    let mut actions = landing_actions(owner);
    actions.extend([
        ("disband", disband(&fleet, DOVER)),
        ("sail", sail(&fleet, &[at(4, 2)])),
        ("attack", naval_attack(&fleet, at(4, 2))),
        ("convoy", convoy_mission(&fleet, "convoy_uk_usa", escort)),
        ("rebase", rebase(&wing, DOVER)),
        ("air mission", air_mission(&wing, cover, DOVER, 1)),
    ]);
    actions
}

/// Pairs each action with the code expected from an unchanged world.
fn cases_with_code(
    actions: Vec<(&'static str, NavalAirAction)>,
    code: ValidationErrorCode,
) -> Vec<RejectionCase> {
    actions
        .into_iter()
        .map(|(label, action)| (label, unchanged as fn(&mut WorldState), action, code))
        .collect()
}

/// Checks that enemy forces look the same as forces that do not exist.
#[test]
fn actions_with_enemy_forces_are_rejected_as_unknown() {
    let actions = one_action_of_each_kind("germany");
    let code = ValidationErrorCode::UnknownVisibleEntity;
    assert_rejected(
        &world_with_forces_of("germany"),
        cases_with_code(actions, code),
    );
}

/// Checks that the forces of a power on the same side cannot be commanded.
#[test]
fn actions_with_allied_forces_are_rejected_as_not_owned() {
    let actions = one_action_of_each_kind("usa");
    let code = ValidationErrorCode::NotOwnedByActivePower;
    assert_rejected(&world_with_forces_of("usa"), cases_with_code(actions, code));
}

/// Checks that a Task Force or wing acts once per turn.
#[test]
fn actions_with_spent_forces_are_rejected() {
    let mut world = world_with_forces_of("uk");
    world
        .set_task_force_mp_and_acted(&slug("uk_fleet"), 4, true)
        .expect("spend the fleet's action");
    world
        .set_air_wing_directive(&slug("uk_wing"), None, true)
        .expect("spend the wing's action");
    let actions = one_action_of_each_kind("uk");
    let code = ValidationErrorCode::AlreadyActed;
    assert_rejected(&world, cases_with_code(actions, code));
}

/// Checks that a unit that has acted can be neither loaded nor landed by a rested Task Force.
#[test]
fn landing_actions_with_spent_units_are_rejected() {
    let mut world = world_with_forces_of("uk");
    for unit in ["uk_ashore", "uk_afloat"] {
        world
            .set_ground_unit_mp_and_acted(&slug(unit), 0, true)
            .expect("spend the unit's action");
    }
    let code = ValidationErrorCode::AlreadyActed;
    assert_rejected(&world, cases_with_code(landing_actions("uk"), code));
}

/// Checks that coordinates off the map are reported as such.
#[test]
fn coordinates_off_the_map_are_rejected() {
    let nowhere = at(99, 9);
    let cover = AirDirectiveKind::AirSuperiority;
    let actions = vec![
        ("disband", disband("uk_fleet", nowhere)),
        ("sail", sail("uk_fleet", &[nowhere])),
        ("attack", naval_attack("uk_fleet", nowhere)),
        ("disembark", disembark("uk_afloat", "uk_fleet", nowhere)),
        ("assault", assault("uk_afloat", "uk_fleet", nowhere)),
        ("rebase", rebase("uk_wing", nowhere)),
        ("air mission", air_mission("uk_wing", cover, nowhere, 1)),
    ];
    let code = ValidationErrorCode::OutOfBounds;
    assert_rejected(&world_with_forces_of("uk"), cases_with_code(actions, code));
}

/// Checks that a minor nation's forces obey the major power that controls it.
#[test]
fn forces_of_a_controlled_minor_nation_accept_orders() {
    let world = world_with_forces_of("canada");
    let order = sail("canada_fleet", &[at(4, 2)]);
    assert_eq!(validate(&world, &order), Ok(()));
}

/// Builds two worlds that look the same to the UK: one without and one with a German destroyer at
/// `(4, 2)`, a garrison on the German beach and fighters over it.
fn worlds_without_and_with_hidden_forces() -> (WorldState, WorldState) {
    let mut open_world = world_with_forces_of("uk");
    usa_enters_war(&mut open_world);
    place_landing_force(&mut open_world, at(26, 4), &[("lst", "transport")]);
    place_wing(&mut open_world, "bomber_1", "bomber", "uk", DOVER);

    let mut hidden_world = open_world.clone();
    place_german_destroyer(&mut hidden_world, at(4, 2));
    place_unit(&mut hidden_world, "garrison", "germany", GERMAN_BEACH);
    let defender = ("jagd_1", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut hidden_world, defender, cover, (GERMAN_BEACH, 5));
    (open_world, hidden_world)
}

/// Checks that legal actions which run into hidden forces stay legal (INV-2).
#[test]
fn hidden_forces_do_not_make_a_legal_action_invalid() {
    let (open_world, hidden_world) = worlds_without_and_with_hidden_forces();
    let bombing = AirDirectiveKind::StrategicBombing;
    for (label, action) in [
        ("sail", sail("uk_fleet", &[at(4, 2)])),
        ("attack", naval_attack("uk_fleet", at(4, 2))),
        ("landing", assault("marines", "landing_force", GERMAN_BEACH)),
        ("bombing", air_mission("bomber_1", bombing, GERMAN_BEACH, 0)),
    ] {
        assert_eq!(validate(&open_world, &action), Ok(()), "{label}");
        assert_eq!(validate(&hidden_world, &action), Ok(()), "{label}");
    }
}

/// Checks that hidden forces change no validation result, whether legal or not (INV-2).
#[test]
fn hidden_forces_do_not_change_any_validation_result() {
    let (open_world, hidden_world) = worlds_without_and_with_hidden_forces();
    for (label, action) in one_action_of_each_kind("uk") {
        let without_hidden_forces = validate(&open_world, &action);
        let with_hidden_forces = validate(&hidden_world, &action);
        assert_eq!(with_hidden_forces, without_hidden_forces, "{label}");
    }
}

/// Checks that rejecting a landing for lack of fuel does not fly its close air support (INV-3).
#[test]
fn rejected_assault_with_close_air_support_changes_nothing() {
    let mut world = uk_turn();
    place_landing_force(&mut world, at(26, 4), &[("lst", "transport")]);
    place_unit(&mut world, "garrison", "germany", GERMAN_BEACH);
    let support = ActiveAirDirectiveKind::CloseAirSupport;
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    place_wing_on_mission(&mut world, bomber, support, (GERMAN_BEACH, 0));
    let interceptor = ("jagd_1", "fighter", "germany", BERLIN);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut world, interceptor, cover, (GERMAN_BEACH, 1));
    // The assault costs ceil(4 / 2) = 2 fuel.
    set_fuel(&mut world, "uk", 1);
    let landing = assault("marines", "landing_force", GERMAN_BEACH);
    let code = ValidationErrorCode::InsufficientResources;
    assert_rejected(&world, vec![("no fuel", unchanged, landing, code)]);
}
