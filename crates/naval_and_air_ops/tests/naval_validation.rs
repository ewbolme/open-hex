//! Accept and reject rules of the naval actions (design section 2.3.2; G-1, G-2, G-3, G-6,
//! INV-3, INV-5). Rejections are checked through the validator and through a direct call.

mod common;

use common::actions::{assemble, convoy_mission, disband, naval_attack, sail};
use common::forces::{
    dock_ship, place_embarked_unit, place_german_submarine, place_task_force, set_fuel, set_owner,
    set_weather,
};
use common::scenario::{
    DOVER, KIEL, NORFOLK, RAIDED_ROUTE, SCAPA, UK_BEACH, at, give_turn_to_germany, nation, slug,
    uk_turn, usa_enters_war,
};
use common::session::{assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode::{
    BelligerentRequired, InsufficientMovementPoints, InsufficientResources, InvalidCommandNode,
    InvalidTarget, InvalidTerrain, NotOwnedByActivePower, OutOfBounds, RuleViolation,
    UnknownVisibleEntity,
};
use sim_core::{ConvoyMissionKind, NavalAirAction, WeatherState, WorldState};

/// Starts the UK turn with one Task Force of the given ships at `(3, 2)`, off Dover.
fn world_with_fleet(ships: &[(&str, &str)]) -> WorldState {
    let mut world = uk_turn();
    place_task_force(&mut world, "squadron", "uk", at(3, 2), ships);
    world
}

/// Assembles the docked `frigate` under another command node or owner.
fn assemble_as(command_node: &str, owner: &str) -> NavalAirAction {
    NavalAirAction::AssembleTaskForce {
        port_hex: DOVER,
        ship_ids: vec![slug("frigate")],
        sea_hex: at(3, 2),
        command_node_id: slug(command_node),
        owner_nation: nation(owner),
    }
}

/// Checks every reason to refuse a Task Force assembly.
#[test]
fn invalid_assembly_is_rejected() {
    let mut world = uk_turn();
    dock_ship(&mut world, "frigate", "destroyer", "uk", DOVER);
    dock_ship(&mut world, "northern_ship", "destroyer", "uk", SCAPA);
    dock_ship(&mut world, "american_ship", "destroyer", "usa", DOVER);
    dock_ship(&mut world, "german_ship", "destroyer", "germany", KIEL);
    let sea = at(3, 2);
    assert_rejected(
        &world,
        vec![
            (
                "port off the map",
                unchanged,
                assemble(at(99, 9), &["frigate"], sea),
                OutOfBounds,
            ),
            (
                "sea hex off the map",
                unchanged,
                assemble(DOVER, &["frigate"], at(99, 9)),
                OutOfBounds,
            ),
            (
                "no port",
                unchanged,
                assemble(UK_BEACH, &["frigate"], sea),
                InvalidTerrain,
            ),
            (
                "land as sea hex",
                unchanged,
                assemble(DOVER, &["frigate"], UK_BEACH),
                InvalidTerrain,
            ),
            (
                "no ships",
                unchanged,
                assemble(DOVER, &[], sea),
                InvalidTarget,
            ),
            (
                "ship twice",
                unchanged,
                assemble(DOVER, &["frigate", "frigate"], sea),
                RuleViolation,
            ),
            (
                "enemy ship",
                unchanged,
                assemble(DOVER, &["german_ship"], sea),
                UnknownVisibleEntity,
            ),
            (
                "allied ship",
                unchanged,
                assemble(DOVER, &["american_ship"], sea),
                NotOwnedByActivePower,
            ),
            (
                "ship in another port",
                unchanged,
                assemble(DOVER, &["northern_ship"], sea),
                InvalidTarget,
            ),
            (
                "allied owner",
                unchanged,
                assemble_as("uk_theater", "usa"),
                NotOwnedByActivePower,
            ),
            (
                "neutral port",
                |world| set_owner(world, DOVER, "usa"),
                assemble(DOVER, &["frigate"], sea),
                RuleViolation,
            ),
            (
                "distant sea hex",
                unchanged,
                assemble(DOVER, &["frigate"], at(5, 2)),
                InvalidTarget,
            ),
            (
                "high command node",
                unchanged,
                assemble_as("uk_high_command", "uk"),
                InvalidCommandNode,
            ),
            (
                "enemy command node",
                unchanged,
                assemble_as("germany_theater", "uk"),
                InvalidCommandNode,
            ),
            (
                "allied command node",
                unchanged,
                assemble_as("usa_theater", "uk"),
                InvalidCommandNode,
            ),
        ],
    );
}

/// Checks every reason to refuse docking a Task Force.
#[test]
fn invalid_disbanding_is_rejected() {
    let world = world_with_fleet(&[("transport_1", "transport")]);
    assert_rejected(
        &world,
        vec![
            (
                "no port",
                unchanged,
                disband("squadron", UK_BEACH),
                InvalidTerrain,
            ),
            (
                "neutral port",
                |world| set_owner(world, DOVER, "usa"),
                disband("squadron", DOVER),
                RuleViolation,
            ),
            (
                "distant port",
                unchanged,
                disband("squadron", SCAPA),
                InvalidTarget,
            ),
            (
                "embarked unit",
                |world| place_embarked_unit(world, "marines", "uk", "squadron"),
                disband("squadron", DOVER),
                RuleViolation,
            ),
        ],
    );
}

/// Checks that a fleet may dock in the port of an ally at war.
#[test]
fn disbanding_in_an_allied_port_is_accepted() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    let ships = [("frigate", "destroyer")];
    place_task_force(&mut world, "squadron", "uk", at(3, 5), &ships);
    assert_eq!(validate(&world, &disband("squadron", NORFOLK)), Ok(()));
}

/// Checks every reason to refuse a path.
#[test]
fn invalid_path_is_rejected() {
    let world = world_with_fleet(&[("frigate", "destroyer")]);
    let seven_steps: Vec<_> = (4..=10).map(|column| at(column, 2)).collect();
    assert_rejected(
        &world,
        vec![
            (
                "empty path",
                unchanged,
                sail("squadron", &[]),
                InvalidTarget,
            ),
            (
                "seven steps with six points",
                unchanged,
                sail("squadron", &seven_steps),
                InsufficientMovementPoints,
            ),
            (
                "gap in the path",
                unchanged,
                sail("squadron", &[at(5, 2)]),
                InvalidTarget,
            ),
            (
                "repeated hex",
                unchanged,
                sail("squadron", &[at(4, 2), at(5, 2), at(4, 2)]),
                InvalidTarget,
            ),
            (
                "land step",
                unchanged,
                sail("squadron", &[UK_BEACH]),
                InvalidTerrain,
            ),
            // Three steps cost ceil(3 x 3 / 6) = 2 fuel, and the first alone costs 1.
            (
                "one fuel short for the whole path",
                |world| set_fuel(world, "uk", 1),
                sail("squadron", &[at(4, 2), at(5, 2), at(6, 2)]),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks that a path using every movement point is still legal.
#[test]
fn path_that_uses_all_movement_points_is_accepted() {
    let world = world_with_fleet(&[("frigate", "destroyer")]);
    let six_steps: Vec<_> = (4..=9).map(|column| at(column, 2)).collect();
    assert_eq!(validate(&world, &sail("squadron", &six_steps)), Ok(()));
}

/// Checks that the exact fuel for a whole path is enough.
#[test]
fn path_with_exactly_enough_fuel_is_accepted() {
    let mut world = world_with_fleet(&[("frigate", "destroyer")]);
    // Three steps cost ceil(3 x 3 / 6) = 2 fuel.
    set_fuel(&mut world, "uk", 2);
    let order = sail("squadron", &[at(4, 2), at(5, 2), at(6, 2)]);
    assert_eq!(validate(&world, &order), Ok(()));
}

/// Checks every reason to refuse an attack by a fleet without a carrier.
#[test]
fn invalid_surface_attack_is_rejected() {
    let world = world_with_fleet(&[("frigate", "destroyer")]);
    assert_rejected(
        &world,
        vec![
            (
                "land target",
                unchanged,
                naval_attack("squadron", UK_BEACH),
                InvalidTerrain,
            ),
            (
                "two hexes without a carrier",
                unchanged,
                naval_attack("squadron", at(5, 2)),
                InvalidTarget,
            ),
            // A destroyer's attack costs ceil(3 / 2) = 2 fuel.
            (
                "one fuel short",
                |world| set_fuel(world, "uk", 1),
                naval_attack("squadron", at(4, 2)),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks range and weather limits of a carrier strike from the western weather zone at
/// `(13, 2)` into the eastern one at `(16, 2)`.
#[test]
fn invalid_carrier_strike_is_rejected() {
    let mut world = uk_turn();
    place_task_force(&mut world, "strike", "uk", at(13, 2), &[("ark", "carrier")]);
    assert_eq!(validate(&world, &naval_attack("strike", at(16, 2))), Ok(()));
    assert_rejected(
        &world,
        vec![
            (
                "four hexes",
                unchanged,
                naval_attack("strike", at(17, 2)),
                InvalidTarget,
            ),
            (
                "storm at the carrier",
                |world| set_weather(world, "west", WeatherState::RoughSeasStorm),
                naval_attack("strike", at(16, 2)),
                RuleViolation,
            ),
            (
                "storm at the target",
                |world| set_weather(world, "east", WeatherState::SnowBlizzard),
                naval_attack("strike", at(16, 2)),
                RuleViolation,
            ),
        ],
    );
}

/// Checks that storms do not stop an attack at distance `1`.
#[test]
fn adjacent_attack_in_a_storm_is_accepted() {
    let mut world = world_with_fleet(&[("frigate", "destroyer")]);
    set_weather(&mut world, "west", WeatherState::RoughSeasStorm);
    assert_eq!(
        validate(&world, &naval_attack("squadron", at(4, 2))),
        Ok(())
    );
}

/// Checks every reason to refuse a convoy mission.
#[test]
fn invalid_convoy_mission_is_rejected() {
    let mut world = world_with_fleet(&[("frigate", "destroyer")]);
    place_task_force(
        &mut world,
        "eastern",
        "uk",
        at(20, 2),
        &[("sloop", "destroyer")],
    );
    let escort = |task_force| convoy_mission(task_force, RAIDED_ROUTE, ConvoyMissionKind::Escort);
    assert_rejected(
        &world,
        vec![(
            "pre-war receiver",
            unchanged,
            escort("squadron"),
            BelligerentRequired,
        )],
    );

    usa_enters_war(&mut world);
    let unknown_route = convoy_mission("squadron", "convoy_nowhere", ConvoyMissionKind::Clear);
    let own_raid = convoy_mission("squadron", RAIDED_ROUTE, ConvoyMissionKind::Raid);
    assert_rejected(
        &world,
        vec![
            ("unknown route", unchanged, unknown_route, InvalidTarget),
            (
                "captured port",
                |world| set_owner(world, DOVER, "germany"),
                escort("squadron"),
                InvalidTarget,
            ),
            (
                "sea zone off the route",
                unchanged,
                escort("eastern"),
                InvalidTarget,
            ),
            (
                "raid on a friendly route",
                unchanged,
                own_raid,
                BelligerentRequired,
            ),
            (
                "one fuel short",
                |world| set_fuel(world, "uk", 1),
                escort("squadron"),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks that a power may not escort its enemy's route.
#[test]
fn escort_of_a_hostile_route_is_rejected() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    place_german_submarine(&mut world, at(10, 2));
    give_turn_to_germany(&mut world);
    let escort = convoy_mission("wolfpack", RAIDED_ROUTE, ConvoyMissionKind::Escort);
    assert_rejected(
        &world,
        vec![("hostile sender", unchanged, escort, BelligerentRequired)],
    );
}
