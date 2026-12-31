//! Accept and reject rules of the landing and air actions (design section 2.3.2; G-3, G-4,
//! INV-3, INV-5).

mod common;

use common::actions::{air_mission, assault, disembark, embark, rebase};
use common::forces::{
    place_embarked_unit, place_task_force, place_unit, place_wing, set_fuel, set_owner, set_weather,
};
use common::scenario::{
    DANZIG, DOVER, EMDEN, GERMAN_BEACH, ISLAND, KIEL, LONDON, NORFOLK, UK_BEACH, at, uk_turn,
    usa_enters_war,
};
use common::session::{assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode::{
    BelligerentRequired, InsufficientResources, InvalidTarget, InvalidTerrain, RuleViolation,
    TargetOccupied,
};
use sim_core::AirDirectiveKind::{
    AirSuperiority, CloseAirSupport, Interdiction, ReconNavalPatrol, StrategicBombing,
};
use sim_core::{HexCoord, WeatherState, WorldState};

/// Starts the UK turn with `marines` aboard the transport group `landing_force` at `sea_hex`.
fn world_with_landing_force(sea_hex: HexCoord) -> WorldState {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "landing_force",
        "uk",
        sea_hex,
        &[("lst_1", "transport")],
    );
    place_embarked_unit(&mut world, "marines", "uk", "landing_force");
    world
}

/// Starts the UK turn with a rested fighter and scout wing in London.
fn world_with_wings() -> WorldState {
    let mut world = uk_turn();
    place_wing(&mut world, "fighter_1", "fighter", "uk", LONDON);
    place_wing(&mut world, "scout_1", "scout", "uk", LONDON);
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

/// Checks every reason to refuse a rebase.
#[test]
fn invalid_rebase_is_rejected() {
    let world = world_with_wings();
    assert_rejected(
        &world,
        vec![
            (
                "same airfield",
                unchanged,
                rebase("scout_1", LONDON),
                InvalidTarget,
            ),
            (
                "no airfield",
                unchanged,
                rebase("scout_1", UK_BEACH),
                InvalidTarget,
            ),
            (
                "neutral airfield",
                unchanged,
                rebase("scout_1", NORFOLK),
                InvalidTarget,
            ),
            (
                "27 hexes with a limit of 6",
                |world| set_owner(world, KIEL, "uk"),
                rebase("scout_1", KIEL),
                InvalidTarget,
            ),
            (
                "no fuel",
                |world| set_fuel(world, "uk", 0),
                rebase("scout_1", DOVER),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks a rebase at exactly three times the scout's range of `2`.
#[test]
fn rebase_at_the_ferry_limit_is_accepted() {
    let mut world = world_with_wings();
    usa_enters_war(&mut world);
    // London (0, 0) to Norfolk (2, 5): two columns and four more rows, so 6 hexes.
    assert_eq!(validate(&world, &rebase("scout_1", NORFOLK)), Ok(()));
}

/// Checks range, radius, weather and fuel limits of air missions.
#[test]
fn air_mission_beyond_its_limits_is_rejected() {
    let world = world_with_wings();
    let patrol = |target, radius| air_mission("fighter_1", ReconNavalPatrol, target, radius);
    assert_eq!(validate(&world, &patrol(at(26, 2), 5)), Ok(()));
    assert_rejected(
        &world,
        vec![
            (
                "27 hexes with a range of 26",
                unchanged,
                patrol(KIEL, 0),
                InvalidTarget,
            ),
            ("radius 6", unchanged, patrol(at(26, 2), 6), InvalidTarget),
            (
                "storm at the airfield",
                |world| set_weather(world, "west", WeatherState::SnowBlizzard),
                patrol(at(26, 2), 1),
                RuleViolation,
            ),
            (
                "storm at the target",
                |world| set_weather(world, "east", WeatherState::RoughSeasStorm),
                patrol(at(26, 2), 1),
                RuleViolation,
            ),
            (
                "three of four fuel",
                |world| set_fuel(world, "uk", 3),
                patrol(at(26, 2), 1),
                InsufficientResources,
            ),
        ],
    );
}

/// Checks which targets each mission kind refuses.
#[test]
fn air_mission_against_the_wrong_target_is_rejected() {
    let world = world_with_wings();
    let mission = |directive, target| air_mission("fighter_1", directive, target, 1);
    let sea = at(10, 2);
    assert_rejected(
        &world,
        vec![
            (
                "close air support at sea",
                unchanged,
                mission(CloseAirSupport, sea),
                InvalidTerrain,
            ),
            (
                "interdiction at sea",
                unchanged,
                mission(Interdiction, sea),
                InvalidTerrain,
            ),
            (
                "bombing at sea",
                unchanged,
                mission(StrategicBombing, sea),
                InvalidTerrain,
            ),
            (
                "interdiction of a neutral",
                unchanged,
                mission(Interdiction, NORFOLK),
                BelligerentRequired,
            ),
            (
                "bombing a neutral",
                unchanged,
                mission(StrategicBombing, NORFOLK),
                BelligerentRequired,
            ),
            (
                "bombing unowned land",
                unchanged,
                mission(StrategicBombing, ISLAND),
                BelligerentRequired,
            ),
        ],
    );
}

/// Checks that air cover may be set over the sea.
#[test]
fn air_superiority_over_the_sea_is_accepted() {
    let world = world_with_wings();
    let cover = air_mission("fighter_1", AirSuperiority, at(10, 2), 5);
    assert_eq!(validate(&world, &cover), Ok(()));
}

/// Checks that a mission may reach exactly the wing's range and no further.
#[test]
fn scout_mission_is_limited_to_two_hexes() {
    let world = world_with_wings();
    let patrol = |target| air_mission("scout_1", ReconNavalPatrol, target, 0);
    // London (0, 0) to (2, 1) is 2 hexes and to (3, 1) is 3 hexes.
    assert_eq!(validate(&world, &patrol(at(2, 1))), Ok(()));
    assert_rejected(
        &world,
        vec![(
            "3 hexes with a range of 2",
            unchanged,
            patrol(at(3, 1)),
            InvalidTarget,
        )],
    );
}
