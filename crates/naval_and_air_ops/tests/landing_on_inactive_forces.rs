//! Landings on a coast held by a unit that cannot be fought because its nation, or the power that
//! controls it, has capitulated, and the same coast while both are active (design sections 2.3.2 and
//! 2.6; G-1, G-4, INV-2, INV-3).

mod common;

use common::actions::{assault, disembark};
use common::forces::{
    aboard, capitulate, fuel, leave_stale_support, only_report, place_landing_force, place_unit,
    place_wing_on_mission, readiness, revealed_hexes, unit_state, wing_state,
};
use common::scenario::{DOVER, ISLAND, POSEN, UK_BEACH, at, hex, slug, uk_turn};
use common::session::{assert_rejected, execute, unchanged, validate};
use fog_of_war::CombatDomain;
use fog_of_war::ValidationErrorCode::TargetOccupied;
use naval_and_air_ops::NavalAirOutcome;
use sim_core::{ActiveAirDirectiveKind, NavalAirAction, WorldState};

/// Starts the UK turn with the landing force off the unowned island, a Finnish unit on the island
/// and support left from an earlier attack. Finland and Germany are still active.
fn world_with_finns_on_the_island() -> WorldState {
    let mut world = uk_turn();
    place_landing_force(&mut world, at(8, 2), &[("lst", "transport")]);
    place_unit(&mut world, "finns", "finland", ISLAND);
    leave_stale_support(&mut world);
    world
}

/// Covers the island with a UK bomber that supports attacks and a Finnish fighter that would
/// intercept it.
fn place_wings_over_the_island(world: &mut WorldState) {
    let sector = (ISLAND, 0);
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    let support = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(world, bomber, support, sector);
    let fighter = ("finnish_wing", "fighter", "finland", POSEN);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(world, fighter, cover, sector);
}

/// Lets the Allies see the island and what stands on it.
fn reveal_island(world: &mut WorldState) {
    world
        .apply_transient_reveals(&slug("allies"), &[hex(ISLAND)])
        .expect("reveal the island");
}

/// Orders the marines to assault the island.
fn island_assault() -> NavalAirAction {
    assault("marines", "landing_force", ISLAND)
}

/// Checks that the marines stay aboard and are spent, that the Task Force can still act but not
/// sail, and that `occupant` is untouched.
fn assert_marines_stay_aboard(before: &WorldState, after: &WorldState, occupant: &str) {
    let marines = unit_state(after, "marines");
    assert_eq!(marines.location, aboard());
    assert_eq!(
        (marines.movement_points_remaining, marines.has_acted),
        (0, true)
    );
    assert_eq!(readiness(after, "landing_force"), (0, false));
    assert_eq!(unit_state(after, occupant), unit_state(before, occupant));
}

/// Checks that an assault was stopped by the Finns: it is paid for, clears support, shows the
/// island to the Allies and has no other result.
fn assert_assault_is_stopped(before: &WorldState, after: &WorldState, outcome: &NavalAirOutcome) {
    assert_marines_stay_aboard(before, after, "finns");
    // The assault costs ceil(4 / 2) = 2 fuel.
    assert_eq!(fuel(after, "uk"), 98);
    assert_eq!(after.turn_meta().combat_support, None);
    assert_eq!(revealed_hexes(after, "allies"), [hex(ISLAND)]);
    assert_eq!(outcome, &NavalAirOutcome::default());
}

/// Checks that the same unit is fought, seen or unseen, while its nation and controlling power are
/// active (G-4).
#[test]
fn unit_of_an_active_power_is_fought() {
    let unseen = world_with_finns_on_the_island();
    let mut seen = unseen.clone();
    reveal_island(&mut seen);
    for (label, world) in [("seen", seen), ("unseen", unseen)] {
        assert_eq!(validate(&world, &island_assault()), Ok(()), "{label}");
        let (_, outcome) = execute(&world, &island_assault());
        only_report(&outcome.combat_reports, CombatDomain::Amphibious, ISLAND);
    }
}

/// Checks that a visible unit whose controlling power has capitulated blocks an assault, as a
/// visible bystander does (G-1, INV-3).
#[test]
fn assault_on_a_visible_unit_of_a_capitulated_power_is_rejected() {
    let mut world = world_with_finns_on_the_island();
    capitulate(&mut world, "germany");
    reveal_island(&mut world);
    let case = (
        "controlling power capitulated",
        unchanged as fn(&mut WorldState),
        island_assault(),
        TargetOccupied,
    );
    assert_rejected(&world, vec![case]);
}

/// Checks that an unseen unit whose controlling power has capitulated stops the landing without
/// combat, support sorties or an error (G-1, INV-2).
#[test]
fn unseen_unit_of_a_capitulated_power_stops_the_assault() {
    let mut world = world_with_finns_on_the_island();
    place_wings_over_the_island(&mut world);
    capitulate(&mut world, "germany");
    let (after, outcome) = execute(&world, &island_assault());
    assert_assault_is_stopped(&world, &after, &outcome);
    for wing in ["bomber_1", "finnish_wing"] {
        assert_eq!(wing_state(&after, wing), wing_state(&world, wing), "{wing}");
    }
}

/// Checks that an unseen unit of a capitulated nation stops the assault and shows the island to
/// the Allies (G-1, INV-2).
#[test]
fn unseen_unit_of_a_capitulated_nation_stops_the_assault() {
    let mut world = world_with_finns_on_the_island();
    capitulate(&mut world, "finland");
    let (after, outcome) = execute(&world, &island_assault());
    assert_assault_is_stopped(&world, &after, &outcome);
}

/// Checks that a capitulated nation's unit stops an accepted assault. The Allies see the island but
/// their view lists no units of capitulated nations, so the validator cannot refuse (G-1, INV-2).
#[test]
fn unit_of_a_capitulated_nation_stops_the_accepted_assault() {
    let mut world = world_with_finns_on_the_island();
    capitulate(&mut world, "finland");
    reveal_island(&mut world);
    assert_eq!(validate(&world, &island_assault()), Ok(()));
    let (after, outcome) = execute(&world, &island_assault());
    assert_assault_is_stopped(&world, &after, &outcome);
}

/// Checks that a capitulated nation's unit, which the view of its former side does not list, stops
/// an accepted landing on a friendly coast (G-1, INV-2).
#[test]
fn unit_of_a_capitulated_nation_stops_the_accepted_disembarkation() {
    let mut world = uk_turn();
    place_landing_force(&mut world, at(3, 2), &[("lst", "transport")]);
    place_unit(&mut world, "canadians", "canada", UK_BEACH);
    capitulate(&mut world, "canada");
    let landing = disembark("marines", "landing_force", UK_BEACH);
    assert_eq!(validate(&world, &landing), Ok(()));
    let (after, outcome) = execute(&world, &landing);
    assert_marines_stay_aboard(&world, &after, "canadians");
    assert_eq!(outcome, NavalAirOutcome::default());
}
