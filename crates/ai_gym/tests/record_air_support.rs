//! Air wings and supported attacks in a power turn (design §2.3.1, "Attacks and wings").

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameOptions, GameRecord};
use common::catalog::{BOMBER, CLEAR_ZONE, FIGHTER, STORM_ZONE, TURNING_ZONE};
use common::games::{play_british_turn, play_script, power_round, stop_after};
use common::orders::{attack, fly, support_from_the_air};
use common::scenario::{
    BERLIN, GERMAN_HEX, GERMANY, LONDON, MATCH_SEED, UK, add_air_wing, add_third_power, at,
    battle_bundle, border_bundle, hex_mut, slug,
};
use sim_core::{AirDirectiveKind, HexCoord};
use turn_engine::{ReplayStep, TurnEngine, replay_steps};

/// Where the British unit stands that the German one attacks.
const BRITISH_HEX: HexCoord = at(9, 1);
/// Capital and airfield of the Axis power Italy.
const ROME: HexCoord = at(15, 3);

/// An attack is supported only while a wing on close air support covers its target in weather that
/// lets it fly.
#[test]
fn attack_is_supported_only_under_a_wing_that_can_fly() {
    let attack = || attack("uk_first", GERMAN_HEX);
    let cases = [
        (
            "the wing covers the target",
            false,
            vec![support_from_the_air("uk_wing", GERMAN_HEX, 1), attack()],
            1,
        ),
        (
            "the target is at the edge of the sector",
            false,
            vec![support_from_the_air("uk_wing", at(11, 1), 1), attack()],
            1,
        ),
        ("the wing has no order", false, vec![attack()], 0),
        (
            "the sector lies elsewhere",
            false,
            vec![support_from_the_air("uk_wing", at(10, 3), 0), attack()],
            0,
        ),
        (
            "the order comes after the attack",
            false,
            vec![attack(), support_from_the_air("uk_wing", GERMAN_HEX, 1)],
            0,
        ),
        (
            "the wing flies another mission",
            false,
            vec![
                fly("uk_wing", AirDirectiveKind::AirSuperiority, GERMAN_HEX, 1),
                attack(),
            ],
            0,
        ),
        (
            "a storm hides the target at the edge of the sector",
            true,
            vec![support_from_the_air("uk_wing", at(11, 1), 1), attack()],
            0,
        ),
    ];
    for (case, is_stormy, steps, supported) in cases {
        let mut bundle = battle_bundle(10_000);
        add_air_wing(&mut bundle, "uk_wing", BOMBER, UK, LONDON);
        if is_stormy {
            hex_mut(&mut bundle, GERMAN_HEX).weather_zone_id = Some(slug(STORM_ZONE));
        }
        let record = play_british_turn(bundle, steps);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.ground_attacks, 1, "{case}");
        assert_eq!(turn.supported_ground_attacks, supported, "{case}");
    }
}

/// A wing of the enemy that covers the target supports nobody's attack but the enemy's.
#[test]
fn wing_of_the_enemy_does_not_support_an_attack() {
    let mut bundle = battle_bundle(10_000);
    add_air_wing(&mut bundle, "german_wing", BOMBER, GERMANY, BERLIN);
    let mission = support_from_the_air("german_wing", GERMAN_HEX, 1);
    let mut engine =
        TurnEngine::from_scenario(bundle.clone(), MATCH_SEED).expect("fixture: the game starts");
    let first_round = [ReplayStep::EndTurn, mission.clone(), ReplayStep::EndTurn];
    replay_steps(&mut engine, &first_round).expect("fixture: the steps are legal");
    let world = engine.world().expect("fixture: a sound engine");
    let wing = &world.entities().air_wings["german_wing"];
    assert!(wing.directive.is_some(), "fixture: the mission lasts");
    let turns = vec![
        (1, GERMANY, vec![mission]),
        (2, UK, vec![attack("uk_first", GERMAN_HEX)]),
    ];
    let record = play_script(bundle, turns, &stop_after(2));
    let turn = power_round(&record, 2, UK);
    assert_eq!((turn.ground_attacks, turn.supported_ground_attacks), (1, 0));
}

/// Lets a wing of Italy, whose airfield lies in `weather_zone`, cover the British front in round 1
/// and Germany attack there in round 2, before the mission of its ally ends.
fn attack_under_an_allied_wing(weather_zone: &str) -> GameRecord {
    let mut bundle = battle_bundle(10_000);
    add_third_power(&mut bundle, "italy", ROME);
    add_air_wing(&mut bundle, "italian_wing", BOMBER, "italy", ROME);
    if weather_zone != CLEAR_ZONE {
        hex_mut(&mut bundle, ROME).weather_zone_id = Some(slug(weather_zone));
    }
    let mission = support_from_the_air("italian_wing", BRITISH_HEX, 1);
    let turns = vec![
        (1, "italy", vec![mission]),
        (2, GERMANY, vec![attack("german", BRITISH_HEX)]),
    ];
    play_script(bundle, turns, &stop_after(2))
}

/// A wing of an ally supports an attack, but not while a storm keeps it on its own airfield.
#[test]
fn allied_wing_supports_an_attack_unless_a_storm_is_at_its_airfield() {
    for (weather_zone, supported) in [(CLEAR_ZONE, 1), (TURNING_ZONE, 0)] {
        let record = attack_under_an_allied_wing(weather_zone);
        let turn = power_round(&record, 2, GERMANY);
        assert_eq!(turn.ground_attacks, 1, "{weather_zone}");
        assert_eq!(turn.supported_ground_attacks, supported, "{weather_zone}");
    }
}

/// Only wings whose type reaches the asked ground-attack value count as ground-attack wings.
#[test]
fn ground_attack_wings_are_counted_from_the_asked_value() {
    for (least_value, wings) in [(1, 2), (2, 2), (3, 1), (20, 1), (21, 0)] {
        let mut bundle = border_bundle();
        add_air_wing(&mut bundle, "uk_fighter", FIGHTER, UK, LONDON);
        add_air_wing(&mut bundle, "uk_bomber", BOMBER, UK, LONDON);
        let options = GameOptions {
            support_wing_min_ground_attack: least_value,
            ..stop_after(1)
        };
        let record = play_script(bundle, Vec::new(), &options);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.air_wings, 2);
        assert_eq!(turn.ground_attack_air_wings, wings, "from {least_value}");
    }
}
