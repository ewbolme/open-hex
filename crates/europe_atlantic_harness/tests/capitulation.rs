//! Capitulation in the released pack (goal G-9, design §2.3.6 of the scenario): which nations fall
//! with their capital alone, and which fall only after they have lost other cities too. The tests
//! hand cities to another power and then evaluate the campaign rules in the order in which the turn
//! engine does at the start of a round.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use campaign_and_events::{
    evaluate_campaign_events, evaluate_capitulations, execute_campaign_action,
};
use common::{city, major, minor, released_pack, slug};
use europe_atlantic_harness::recorded::RECORDED_MATCH_SEED;
use scenario_schema::{EventId, NationId};
use sim_core::{CampaignAction, PlayableSide, WorldState};

/// Cities whose loss takes Germany to its threshold even after its morale rose with the fall of
/// Poland and of France.
const GERMAN_CITIES: [&str; 5] = ["Essen", "Hamburg", "Munich", "Vienna", "Koenigsberg"];

/// Builds the world of round 1 from the released pack.
fn start_world() -> WorldState {
    WorldState::from_scenario(released_pack().bundle, RECORDED_MATCH_SEED)
        .expect("sim_core builds the initial world")
}

/// Puts the named cities under the control of a major power.
fn occupy(world: &mut WorldState, cities: &[&str], occupier: &str) {
    let pack = released_pack();
    for name in cities {
        let (coord, _) = city(&pack, name);
        let hex = world.static_scenario().hex_id(coord).expect("a map hex");
        world
            .set_hex_owner(hex, Some(major(occupier)))
            .expect("the city can change hands");
    }
}

/// Evaluates the events and then the capitulations once, and returns the nations that fell.
fn nations_that_fall(world: &mut WorldState) -> Vec<NationId> {
    evaluate_campaign_events(world).expect("the events can be evaluated");
    evaluate_capitulations(world)
        .expect("the capitulations can be evaluated")
        .capitulated_nations
}

/// Reads the morale of a major power in basis points.
fn morale_of(world: &WorldState, power: &str) -> u16 {
    world.diplomacy_weather().major_powers[power].morale_bps
}

/// Lets the rounds pass until Italy is asked about the war, and answers that it stays out.
fn keep_italy_out_of_the_war(world: &mut WorldState) {
    let decision: EventId = slug("italian_war_decision");
    let max_rounds = released_pack().bundle.meta.calendar.max_rounds;
    for round in 2..=max_rounds {
        world
            .advance_turn(round, PlayableSide::Axis, slug("italy"))
            .expect("the next round can begin");
        evaluate_campaign_events(world).expect("the events can be evaluated");
        if world
            .diplomacy_weather()
            .pending_decisions
            .contains_key(&decision)
        {
            break;
        }
    }
    let answer = CampaignAction::RespondDecision {
        event_id: decision,
        option_id: slug("stay_out_of_the_war"),
    };
    execute_campaign_action(world, &answer).expect("Italy can answer");
}

/// Checks the nations whose capital alone decides, each in a world of its own.
#[test]
fn nation_capitulates_when_germany_holds_its_capital() {
    for (nation, capital) in [
        (minor("poland"), "Warsaw"),
        (minor("norway"), "Oslo"),
        (minor("greece"), "Athens"),
        (major("france"), "Paris"),
    ] {
        let mut world = start_world();
        occupy(&mut world, &[capital], "germany");
        assert_eq!(nations_that_fall(&mut world), [nation], "{capital} is lost");
    }
}

/// Checks Germany at its starting morale without its capital.
#[test]
fn germany_fights_on_when_only_berlin_is_lost() {
    let mut world = start_world();
    occupy(&mut world, &["Berlin"], "uk");
    assert_eq!(nations_that_fall(&mut world), []);
}

/// Checks Germany at the highest morale that the events give it, after its victories.
#[test]
fn germany_capitulates_when_berlin_and_five_other_cities_are_lost() {
    let mut world = start_world();
    occupy(&mut world, &["Warsaw", "Paris"], "germany");
    assert_eq!(
        nations_that_fall(&mut world),
        [minor("poland"), major("france")]
    );
    assert_eq!(nations_that_fall(&mut world), [], "morale rises");

    occupy(&mut world, &GERMAN_CITIES, "uk");
    occupy(&mut world, &["Berlin"], "uk");
    assert!(nations_that_fall(&mut world).contains(&major("germany")));
}

/// Checks Italy at its starting morale without its capital.
#[test]
fn italy_fights_on_when_only_rome_is_lost() {
    let mut world = start_world();
    occupy(&mut world, &["Rome"], "uk");
    assert_eq!(nations_that_fall(&mut world), []);
}

/// Checks Italy at the highest morale that the events give it: it stayed out of the war in 1940 and
/// the Axis took Suez.
#[test]
fn italy_capitulates_when_rome_naples_and_tripoli_are_lost() {
    let mut world = start_world();
    keep_italy_out_of_the_war(&mut world);
    occupy(&mut world, &["Suez"], "italy");
    assert_eq!(nations_that_fall(&mut world), [], "morale rises");
    assert_eq!(morale_of(&world, "italy"), 7200, "both gains count");

    occupy(&mut world, &["Tripoli", "Naples", "Rome"], "uk");
    assert_eq!(nations_that_fall(&mut world), [major("italy")]);
}

/// Checks each city whose loss to the Allies costs its nation morale, in basis points, each in a
/// world of its own.
#[test]
fn nation_loses_morale_when_the_allies_take_its_city() {
    for (nation, city_name, loss) in [
        ("italy", "Naples", 2000),
        ("italy", "Tripoli", 1200),
        ("germany", "Essen", 1500),
        ("germany", "Hamburg", 1000),
        ("germany", "Munich", 1000),
        ("germany", "Vienna", 1000),
        ("germany", "Koenigsberg", 1000),
        ("germany", "Prague", 500),
        ("germany", "Kiel", 500),
    ] {
        let mut world = start_world();
        let morale_before = morale_of(&world, nation);
        occupy(&mut world, &[city_name], "uk");
        evaluate_campaign_events(&mut world).expect("the events can be evaluated");
        assert_eq!(
            morale_of(&world, nation),
            morale_before - loss,
            "{city_name} is lost"
        );
    }
}
