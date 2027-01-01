//! Accept and reject rules of rebasing and air missions (design section 2.3.2; G-1, G-5, INV-3,
//! INV-5).

mod common;

use common::actions::{air_mission, rebase};
use common::forces::{place_wing, set_fuel, set_owner, set_weather};
use common::scenario::{
    DOVER, ISLAND, KIEL, LONDON, NORFOLK, UK_BEACH, at, uk_turn, usa_enters_war,
};
use common::session::{assert_rejected, unchanged, validate};
use fog_of_war::ValidationErrorCode::{
    BelligerentRequired, InsufficientResources, InvalidTarget, InvalidTerrain, RuleViolation,
};
use sim_core::AirDirectiveKind::{
    AirSuperiority, CloseAirSupport, Interdiction, ReconNavalPatrol, StrategicBombing,
};
use sim_core::{WeatherState, WorldState};

/// Starts the UK turn with a rested fighter and scout wing in London.
fn world_with_wings() -> WorldState {
    let mut world = uk_turn();
    place_wing(&mut world, "fighter_1", "fighter", "uk", LONDON);
    place_wing(&mut world, "scout_1", "scout", "uk", LONDON);
    world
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
