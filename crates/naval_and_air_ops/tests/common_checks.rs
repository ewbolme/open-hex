//! Checks shared by every action: ownership, readiness, bounds, engine preconditions and hidden
//! information (design sections 2.2.2, 2.3.1 and 2.3.2; INV-2, INV-3).

mod common;

use common::actions::{
    air_mission, assault, convoy_mission, disband, disembark, embark, naval_attack, rebase, sail,
};
use common::forces::{
    capitulate, place_embarked_unit, place_task_force, place_unit, place_wing,
    place_wing_on_mission,
};
use common::scenario::{
    BERLIN, DOVER, GERMAN_BEACH, KIEL, LONDON, UK_BEACH, at, hex, slug, uk_turn, usa_enters_war,
};
use common::session::{RejectionCase, assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode;
use naval_and_air_ops::{
    NavalAirError, NavalAirErrorCode, clear_ground_attack_support, execute_naval_air_action,
    expire_air_interdiction, expire_power_missions, reconcile_captured_facility,
    resolve_convoy_operations, resolve_ground_attack_support,
};
use sim_core::{
    ActiveAirDirectiveKind, AirDirectiveKind, ConvoyMissionKind, HexId, NavalAirAction,
    PlayableSide, WorldState,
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

/// Lists one otherwise plausible action of each kind but assembly for the forces of `owner`.
fn one_action_of_each_kind(owner: &str) -> Vec<(&'static str, NavalAirAction)> {
    let fleet = format!("{owner}_fleet");
    let wing = format!("{owner}_wing");
    let afloat = format!("{owner}_afloat");
    let ashore = format!("{owner}_ashore");
    let escort = ConvoyMissionKind::Escort;
    let cover = AirDirectiveKind::AirSuperiority;
    vec![
        ("disband", disband(&fleet, DOVER)),
        ("sail", sail(&fleet, &[at(4, 2)])),
        ("attack", naval_attack(&fleet, at(4, 2))),
        ("embark", embark(&ashore, &fleet)),
        ("disembark", disembark(&afloat, &fleet, UK_BEACH)),
        ("assault", assault(&afloat, &fleet, UK_BEACH)),
        ("convoy", convoy_mission(&fleet, "convoy_uk_usa", escort)),
        ("rebase", rebase(&wing, DOVER)),
        ("air mission", air_mission(&wing, cover, DOVER, 1)),
    ]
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
    let mut actions = one_action_of_each_kind("uk");
    actions.retain(|(label, _)| ["embark", "disembark", "assault"].contains(label));
    let code = ValidationErrorCode::AlreadyActed;
    assert_rejected(&world, cases_with_code(actions, code));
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

/// Checks that forces the active side cannot see never change a validation result (INV-2).
#[test]
fn hidden_forces_do_not_change_any_validation_result() {
    let mut visible_world = world_with_forces_of("uk");
    usa_enters_war(&mut visible_world);
    place_task_force(
        &mut visible_world,
        "invaders",
        "uk",
        at(26, 4),
        &[("lst", "transport")],
    );
    place_embarked_unit(&mut visible_world, "commandos", "uk", "invaders");

    let mut hidden_world = visible_world.clone();
    place_task_force(
        &mut hidden_world,
        "raiders",
        "germany",
        at(4, 2),
        &[("z_1", "destroyer")],
    );
    place_unit(&mut hidden_world, "garrison", "germany", GERMAN_BEACH);
    let defender = ("jagdwing", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut hidden_world, defender, cover, (GERMAN_BEACH, 5));

    let mut actions = one_action_of_each_kind("uk");
    let bombing = AirDirectiveKind::StrategicBombing;
    actions.push(("landing", assault("commandos", "invaders", GERMAN_BEACH)));
    actions.push(("bombing", air_mission("uk_wing", bombing, GERMAN_BEACH, 0)));
    for (label, action) in actions {
        let without_hidden_forces = validate(&visible_world, &action);
        let with_hidden_forces = validate(&hidden_world, &action);
        assert_eq!(with_hidden_forces, without_hidden_forces, "{label}");
    }
}

/// Checks that a call failed its precondition and left the world unchanged.
fn assert_precondition_failure<T: std::fmt::Debug>(
    label: &str,
    mut world: WorldState,
    call: impl FnOnce(&mut WorldState) -> Result<T, NavalAirError>,
) {
    let hash_before = world.compute_hash();
    let error = call(&mut world).expect_err(label);
    assert_eq!(error.code, NavalAirErrorCode::PreconditionFailed, "{label}");
    assert_eq!(world.compute_hash(), hash_before, "{label}");
}

/// Checks the entry points that a declared victor closes.
#[test]
fn victory_closes_actions_support_and_convoys() {
    let mut world = world_with_forces_of("uk");
    world.set_victor(PlayableSide::Allies).expect("set victor");
    assert_precondition_failure("action", world.clone(), |world| {
        execute_naval_air_action(world, &sail("uk_fleet", &[at(4, 2)]))
    });
    assert_precondition_failure("support", world.clone(), |world| {
        resolve_ground_attack_support(world, hex(GERMAN_BEACH))
    });
    assert_precondition_failure("convoys", world, resolve_convoy_operations);
}

/// Checks that clean-up functions still work after a victory.
#[test]
fn victory_leaves_clean_up_functions_open() {
    let mut world = uk_turn();
    world.set_victor(PlayableSide::Allies).expect("set victor");
    clear_ground_attack_support(&mut world);
    expire_power_missions(&mut world, &slug("uk")).expect("missions expire");
    expire_air_interdiction(&mut world, PlayableSide::Axis).expect("interdiction expires");
    let owner = common::scenario::nation("germany");
    reconcile_captured_facility(&mut world, hex(KIEL), &owner).expect("the base is reconciled");
}

/// Checks that a capitulated active power can neither act nor get support.
#[test]
fn capitulated_active_power_is_refused() {
    let mut world = world_with_forces_of("uk");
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
    let owner = common::scenario::nation("germany");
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

/// Checks that rejecting a landing for lack of fuel does not fly its close air support (INV-3).
#[test]
fn rejected_assault_with_close_air_support_changes_nothing() {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "invaders",
        "uk",
        at(26, 4),
        &[("lst", "transport")],
    );
    place_embarked_unit(&mut world, "commandos", "uk", "invaders");
    place_unit(&mut world, "garrison", "germany", GERMAN_BEACH);
    let support = ActiveAirDirectiveKind::CloseAirSupport;
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    place_wing_on_mission(&mut world, bomber, support, (GERMAN_BEACH, 0));
    let interceptor = ("jagdwing", "fighter", "germany", BERLIN);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut world, interceptor, cover, (GERMAN_BEACH, 1));
    // The assault costs ceil(4 / 2) = 2 fuel.
    common::forces::set_fuel(&mut world, "uk", 1);
    let landing = assault("commandos", "invaders", GERMAN_BEACH);
    let code = ValidationErrorCode::InsufficientResources;
    assert_rejected(&world, vec![("no fuel", unchanged, landing, code)]);
}
