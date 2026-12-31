//! Accept and reject rules of embarking, disembarking and assaulting (design section 2.3.2; G-1,
//! G-4, INV-3, INV-5).

mod common;

use common::actions::{assault, disembark, embark};
use common::forces::{
    place_embarked_unit, place_landing_force, place_task_force, place_unit, set_fuel, set_owner,
    set_weather,
};
use common::scenario::{DANZIG, EMDEN, GERMAN_BEACH, ISLAND, UK_BEACH, at, uk_turn};
use common::session::{assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode::{
    BelligerentRequired, InsufficientResources, InvalidTarget, InvalidTerrain, RuleViolation,
    TargetOccupied,
};
use sim_core::{HexCoord, WeatherState, WorldState};

/// Starts the UK turn with the marines aboard one transport at `sea_hex`.
fn world_with_landing_force(sea_hex: HexCoord) -> WorldState {
    let mut world = uk_turn();
    place_landing_force(&mut world, sea_hex, &[("lst_1", "transport")]);
    world
}

/// Checks every reason to refuse loading a unit.
#[test]
fn invalid_embarkation_is_rejected() {
    let mut world = world_with_landing_force(at(3, 2));
    place_unit(&mut world, "coastal_unit", "uk", UK_BEACH);
    place_unit(&mut world, "inland_unit", "uk", at(0, 1));
    assert_rejected(
        &world,
        vec![
            (
                "unit inland",
                unchanged,
                embark("inland_unit", "landing_force"),
                InvalidTarget,
            ),
            (
                "unit already aboard",
                unchanged,
                embark("marines", "landing_force"),
                InvalidTarget,
            ),
            (
                "both berths taken",
                |world| place_embarked_unit(world, "second_unit", "uk", "landing_force"),
                embark("coastal_unit", "landing_force"),
                RuleViolation,
            ),
        ],
    );
}

/// Checks every reason to refuse a landing on a friendly coast.
#[test]
fn invalid_disembarkation_is_rejected() {
    let mut world = world_with_landing_force(at(3, 2));
    place_task_force(
        &mut world,
        "off_germany",
        "uk",
        at(26, 3),
        &[("lst_2", "transport")],
    );
    place_embarked_unit(&mut world, "commandos", "uk", "off_germany");
    place_task_force(
        &mut world,
        "off_island",
        "uk",
        at(8, 2),
        &[("lst_3", "transport")],
    );
    place_embarked_unit(&mut world, "rangers", "uk", "off_island");
    let ashore = |target| disembark("marines", "landing_force", target);
    assert_rejected(
        &world,
        vec![
            ("sea target", unchanged, ashore(at(4, 2)), InvalidTerrain),
            (
                "unit aboard another fleet",
                unchanged,
                disembark("commandos", "landing_force", UK_BEACH),
                InvalidTarget,
            ),
            ("inland target", unchanged, ashore(at(1, 1)), InvalidTarget),
            (
                "hostile coast",
                unchanged,
                disembark("commandos", "off_germany", GERMAN_BEACH),
                InvalidTarget,
            ),
            (
                "unowned coast",
                unchanged,
                disembark("rangers", "off_island", ISLAND),
                InvalidTarget,
            ),
            (
                "occupied coast",
                |world| place_unit(world, "guards", "uk", UK_BEACH),
                ashore(UK_BEACH),
                TargetOccupied,
            ),
        ],
    );
}

/// Checks every reason to refuse an assault.
#[test]
fn invalid_assault_is_rejected() {
    let mut world = world_with_landing_force(at(26, 3));
    place_task_force(
        &mut world,
        "off_island",
        "uk",
        at(8, 2),
        &[("lst_2", "transport")],
    );
    place_embarked_unit(&mut world, "rangers", "uk", "off_island");
    let landing = |target| assault("marines", "landing_force", target);
    assert_rejected(
        &world,
        vec![
            ("sea target", unchanged, landing(at(25, 3)), InvalidTerrain),
            (
                "unit aboard another fleet",
                unchanged,
                assault("rangers", "landing_force", GERMAN_BEACH),
                InvalidTarget,
            ),
            ("distant target", unchanged, landing(EMDEN), InvalidTarget),
            (
                "friendly coast",
                |world| set_owner(world, GERMAN_BEACH, "uk"),
                landing(GERMAN_BEACH),
                InvalidTarget,
            ),
            (
                "neutral coast",
                |world| set_owner(world, GERMAN_BEACH, "usa"),
                landing(GERMAN_BEACH),
                BelligerentRequired,
            ),
            // The assault costs ceil(4 / 2) = 2 fuel.
            (
                "one fuel short",
                |world| set_fuel(world, "uk", 1),
                landing(GERMAN_BEACH),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks that a visible allied unit on an unowned coast blocks an assault there.
#[test]
fn assault_on_a_visible_allied_unit_is_rejected() {
    let mut world = world_with_landing_force(at(8, 2));
    place_unit(&mut world, "americans", "usa", ISLAND);
    let landing = assault("marines", "landing_force", ISLAND);
    assert_eq!(validate(&world, &landing), Err(TargetOccupied));
}

/// Checks that a storm at either hex stops all three landing actions. The Task Force lies in the
/// eastern weather zone and Danzig in the inland one.
#[test]
fn landing_actions_in_a_storm_are_rejected() {
    let hostile_coast = world_with_landing_force(at(27, 0));
    let mut friendly_coast = hostile_coast.clone();
    set_owner(&mut friendly_coast, DANZIG, "uk");
    let mut occupied_coast = friendly_coast.clone();
    place_unit(&mut occupied_coast, "garrison", "uk", DANZIG);
    let landings = [
        (
            "assault",
            hostile_coast,
            assault("marines", "landing_force", DANZIG),
        ),
        (
            "disembark",
            friendly_coast,
            disembark("marines", "landing_force", DANZIG),
        ),
        (
            "embark",
            occupied_coast,
            embark("garrison", "landing_force"),
        ),
    ];
    for (label, world, action) in landings {
        assert_eq!(
            validate(&world, &action),
            Ok(()),
            "{label} in clear weather"
        );
        assert_rejected(
            &world,
            vec![
                (
                    label,
                    |world| set_weather(world, "east", WeatherState::RoughSeasStorm),
                    action.clone(),
                    RuleViolation,
                ),
                (
                    label,
                    |world| set_weather(world, "inland", WeatherState::SnowBlizzard),
                    action,
                    RuleViolation,
                ),
            ],
        );
    }
}
