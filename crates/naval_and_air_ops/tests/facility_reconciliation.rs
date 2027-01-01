//! Evacuation of captured ports and airfields (design section 2.9; G-7, INV-4).

mod common;

use common::forces::{
    capitulate, dock_ship, place_task_force, place_wing, set_owner,
    set_wing_strength_and_experience, wing_state,
};
use common::scenario::{
    BERLIN, DANZIG, DOVER, EMDEN, KIEL, NORFOLK, POSEN, at, hex, nation, slug, uk_turn,
    usa_enters_war,
};
use fog_of_war::{AnnotatedDomainEvent, EventAttribution};
use naval_and_air_ops::{NavalAirOutcome, reconcile_captured_facility};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, DomainEvent, HexCoord, VeterancyXp, WorldState,
};

/// Starts the UK turn just after the UK captured Kiel.
fn world_with_captured_kiel() -> WorldState {
    let mut world = uk_turn();
    set_owner(&mut world, KIEL, "uk");
    world
}

/// Reconciles `facility` for `new_owner` and checks that ships are conserved (INV-4).
fn reconcile(world: &mut WorldState, facility: HexCoord, new_owner: &str) -> NavalAirOutcome {
    let outcome = reconcile_captured_facility(world, hex(facility), &nation(new_owner))
        .expect("reconciliation succeeds");
    world.verify_cinv6().expect("ships and units are conserved");
    outcome
}

/// Checks that a call returns nothing and leaves the world unchanged.
fn assert_reconcile_changes_nothing(world: &mut WorldState, facility: HexCoord, new_owner: &str) {
    let hash_before = world.compute_hash();
    let outcome = reconcile(world, facility, new_owner);
    assert_eq!(outcome, NavalAirOutcome::default());
    assert_eq!(world.compute_hash(), hash_before);
}

/// Ships and wings listed by one event, in the order relocated ships, destroyed ships, relocated
/// wings, destroyed wings.
type EvacuationLists<'a> = [&'a [&'a str]; 4];

/// Builds the event that `side` receives for the evacuation of Kiel.
fn kiel_event(side: &str, lists: EvacuationLists<'_>) -> AnnotatedDomainEvent {
    let [
        relocated_ships,
        destroyed_ships,
        relocated_wings,
        destroyed_wings,
    ] = lists;
    AnnotatedDomainEvent {
        event: DomainEvent::FacilityReconciled {
            hex: KIEL,
            relocated_ships: relocated_ships.iter().map(|ship| slug(ship)).collect(),
            destroyed_ships: destroyed_ships.iter().map(|ship| slug(ship)).collect(),
            relocated_air_wings: relocated_wings.iter().map(|wing| slug(wing)).collect(),
            destroyed_air_wings: destroyed_wings.iter().map(|wing| slug(wing)).collect(),
        },
        attribution: EventAttribution {
            former_facility_owner_side: Some(slug(side)),
            moving_entity_side: None,
            contacted_entity_side: None,
        },
    }
}

/// Returns `(port, hit points)` of a docked ship.
fn berth(world: &WorldState, ship: &str) -> (sim_core::HexId, u16) {
    let docked = &world.entities().port_ships[ship];
    (docked.port_hex, docked.hp_bps)
}

/// Checks the nearest port by sea and the damage of the escape.
#[test]
fn ship_escapes_to_the_nearest_port_with_damage() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    let outcome = reconcile(&mut world, KIEL, "uk");
    // Danzig by (26, 2), (26, 1), (27, 0) and Emden by (26, 3), (26, 4), (26, 5) are both three
    // sea hexes away, so the lower HexId wins.
    assert_eq!(berth(&world, "z_1"), (hex(DANZIG), 8_000));
    assert_eq!(
        outcome.events,
        [kiel_event("axis", [&["z_1"], &[], &[], &[]])]
    );
    assert!(outcome.combat_reports.is_empty());
}

/// Checks that a hostile fleet across the way does not divert the ship from Danzig.
#[test]
fn ship_escapes_past_a_hostile_fleet() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    let ships = [("frigate", "destroyer")];
    place_task_force(&mut world, "blockade", "uk", at(27, 0), &ships);
    reconcile(&mut world, KIEL, "uk");
    assert_eq!(berth(&world, "z_1"), (hex(DANZIG), 8_000));
}

/// Checks that Emden, three sea hexes away, is chosen over Dover, which is 24 away but has the
/// lower HexId, and that captured Danzig is no refuge.
#[test]
fn ship_prefers_the_nearest_port_to_the_lowest_hex_id() {
    let mut world = world_with_captured_kiel();
    set_owner(&mut world, DANZIG, "uk");
    set_owner(&mut world, DOVER, "germany");
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    reconcile(&mut world, KIEL, "uk");
    assert_eq!(berth(&world, "z_1"), (hex(EMDEN), 8_000));
}

/// Checks the longest escape: Dover is 24 sea hexes from Kiel but 25 from Danzig.
#[test]
fn ship_escapes_through_at_most_24_sea_hexes() {
    let mut world = world_with_captured_kiel();
    for lost_port in [DANZIG, EMDEN] {
        set_owner(&mut world, lost_port, "uk");
    }
    set_owner(&mut world, DOVER, "germany");
    dock_ship(&mut world, "from_kiel", "destroyer", "germany", KIEL);
    dock_ship(&mut world, "from_danzig", "destroyer", "germany", DANZIG);
    reconcile(&mut world, KIEL, "uk");
    reconcile(&mut world, DANZIG, "uk");
    assert_eq!(berth(&world, "from_kiel"), (hex(DOVER), 8_000));
    assert!(!world.entities().port_ships.contains_key("from_danzig"));
}

/// Checks that a ship with no more than the escape damage left is destroyed.
#[test]
fn ship_too_damaged_to_escape_is_destroyed() {
    let mut world = world_with_captured_kiel();
    for (ship, hp_bps) in [("z_1", 2_000), ("z_2", 2_001)] {
        dock_ship(&mut world, ship, "destroyer", "germany", KIEL);
        world
            .set_port_ship_hp_and_xp(&slug(ship), hp_bps, VeterancyXp::ZERO, None)
            .expect("damage ship");
    }
    let outcome = reconcile(&mut world, KIEL, "uk");
    assert_eq!(
        outcome.events,
        [kiel_event("axis", [&["z_2"], &["z_1"], &[], &[]])]
    );
    assert_eq!(berth(&world, "z_2"), (hex(DANZIG), 1));
}

/// Checks that a wing flees to the nearest airfield in range without its mission, and that one
/// without an airfield in range is destroyed.
#[test]
fn wings_escape_within_their_range_or_are_destroyed() {
    let mut world = world_with_captured_kiel();
    place_wing(&mut world, "jagd_1", "fighter", "germany", KIEL);
    place_wing(&mut world, "scout_1", "scout", "germany", KIEL);
    let mission = ActiveAirDirective {
        directive: ActiveAirDirectiveKind::AirSuperiority,
        target_hex: hex(KIEL),
        radius_hexes: 1,
    };
    world
        .set_air_wing_directive(&slug("jagd_1"), Some(mission), true)
        .expect("assign mission");
    let outcome = reconcile(&mut world, KIEL, "uk");

    // Berlin and Posen are both 3 hexes away; the scout's range is 2.
    let fighter = wing_state(&world, "jagd_1");
    assert_eq!(
        (fighter.airfield_hex, fighter.strength_bps),
        (hex(BERLIN), 8_000)
    );
    assert_eq!((&fighter.directive, fighter.has_acted), (&None, true));
    assert_eq!(
        outcome.events,
        [kiel_event("axis", [&[], &[], &["jagd_1"], &["scout_1"]])]
    );
}

/// Checks that Posen, 3 hexes away, is chosen over Dover, which is 25 away and in range but has
/// the lower HexId.
#[test]
fn wing_prefers_the_nearest_airfield_to_the_lowest_hex_id() {
    let mut world = world_with_captured_kiel();
    set_owner(&mut world, BERLIN, "uk");
    set_owner(&mut world, DOVER, "germany");
    place_wing(&mut world, "jagd_1", "fighter", "germany", KIEL);
    reconcile(&mut world, KIEL, "uk");
    assert_eq!(wing_state(&world, "jagd_1").airfield_hex, hex(POSEN));
}

/// Checks that a wing with no more than the escape damage left is destroyed.
#[test]
fn wing_too_damaged_to_escape_is_destroyed() {
    let mut world = world_with_captured_kiel();
    for (wing, strength_bps) in [("jagd_1", 2_000), ("jagd_2", 2_001)] {
        place_wing(&mut world, wing, "fighter", "germany", KIEL);
        set_wing_strength_and_experience(&mut world, wing, strength_bps, 0);
    }
    let outcome = reconcile(&mut world, KIEL, "uk");
    assert_eq!(
        outcome.events,
        [kiel_event("axis", [&[], &[], &["jagd_2"], &["jagd_1"]])]
    );
    assert_eq!(wing_state(&world, "jagd_2").strength_bps, 1);
}

/// Checks that forces friendly with the new owner stay where they are.
#[test]
fn friendly_forces_stay() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    dock_ship(&mut world, "reuben", "destroyer", "usa", NORFOLK);
    set_owner(&mut world, NORFOLK, "uk");
    assert_reconcile_changes_nothing(&mut world, NORFOLK, "uk");
}

/// Checks that the forces of a capitulated power are destroyed instead of relocated.
#[test]
fn forces_of_a_capitulated_power_are_destroyed() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    place_wing(&mut world, "jagd_1", "fighter", "germany", KIEL);
    capitulate(&mut world, "germany");
    let outcome = reconcile(&mut world, KIEL, "uk");
    assert_eq!(
        outcome.events,
        [kiel_event("axis", [&[], &["z_1"], &[], &["jagd_1"]])]
    );
}

/// Checks that a capitulated minor nation's forces are destroyed even at a base that its own
/// controlling power holds.
#[test]
fn forces_of_a_capitulated_minor_nation_are_destroyed_at_a_friendly_base() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "haida", "destroyer", "canada", KIEL);
    place_wing(&mut world, "canadian_wing", "fighter", "canada", KIEL);
    capitulate(&mut world, "canada");
    let outcome = reconcile(&mut world, KIEL, "uk");
    let destroyed = [&[], &["haida"][..], &[], &["canadian_wing"]];
    assert_eq!(outcome.events, [kiel_event("allies", destroyed)]);
    assert!(!world.entities().port_ships.contains_key("haida"));
    assert!(!world.entities().air_wings.contains_key("canadian_wing"));
}

/// Checks that a repeated call changes nothing.
#[test]
fn repeated_reconciliation_changes_nothing() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    reconcile(&mut world, KIEL, "uk");
    assert_reconcile_changes_nothing(&mut world, KIEL, "uk");
}

/// Checks a port that the UK takes and Germany retakes before the first call: the outdated event
/// does nothing and the later one moves only the UK's forces.
#[test]
fn port_that_changes_hands_twice_follows_the_live_owner() {
    let mut world = world_with_captured_kiel();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    dock_ship(&mut world, "frigate", "destroyer", "uk", KIEL);
    set_owner(&mut world, KIEL, "germany");
    assert_reconcile_changes_nothing(&mut world, KIEL, "uk");

    let outcome = reconcile(&mut world, KIEL, "germany");
    assert_eq!(
        outcome.events,
        [kiel_event("allies", [&["frigate"], &[], &[], &[]])]
    );
    assert_eq!(berth(&world, "z_1"), (hex(KIEL), 10_000));
}

/// Checks that each side gets its own event, in side order, when both must leave.
#[test]
fn each_side_receives_only_its_own_evacuation() {
    let mut world = uk_turn();
    dock_ship(&mut world, "z_1", "destroyer", "germany", KIEL);
    dock_ship(&mut world, "frigate", "destroyer", "uk", KIEL);
    // The pre-war USA is neutral to both sides.
    set_owner(&mut world, KIEL, "usa");
    let outcome = reconcile(&mut world, KIEL, "usa");
    let expected = [
        kiel_event("allies", [&["frigate"], &[], &[], &[]]),
        kiel_event("axis", [&["z_1"], &[], &[], &[]]),
    ];
    assert_eq!(outcome.events, expected);
}
