//! Task Force assembly, docking, sailing and contact (design section 2.4; G-2, INV-4, INV-5).

mod common;

use common::actions::{assemble, disband, sail};
use common::exchange::{NAVAL_COMBAT, exchange, ship_loss};
use common::forces::{
    dock_ship, fuel, only_report, place_german_destroyer, place_german_submarine,
    place_neutral_destroyer, place_task_force, readiness, revealed_hexes, set_fuel,
    set_ship_hp_and_experience, ship_at_sea, task_force_state,
};
use common::scenario::{DOVER, at, hex, nation, slug, uk_turn, usa_enters_war};
use common::session::execute;
use fog_of_war::{AnnotatedDomainEvent, CombatDomain, EventAttribution};
use naval_and_air_ops::NavalAirOutcome;
use sim_core::{DomainEvent, VeterancyXp, WorldState};

/// Starts the UK turn with a destroyer docked in Dover and another power's destroyer at `(3, 2)`.
fn world_with_waiting_fleet(owner: &str) -> WorldState {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "waiting",
        owner,
        at(3, 2),
        &[("waiting_ship", "destroyer")],
    );
    dock_ship(&mut world, "frigate", "destroyer", "uk", DOVER);
    world
}

/// Starts the UK turn with a rested destroyer at `(5, 2)`.
fn world_with_destroyer() -> WorldState {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "squadron",
        "uk",
        at(5, 2),
        &[("frigate", "destroyer")],
    );
    world
}

/// Returns the hit points left to `ship` after one full-strength destroyer fought another: attack
/// 20 on durability 20 x 100 / 100 = 20.
fn hp_after_even_exchange(before: &WorldState, ship: &str) -> u16 {
    10_000 - ship_loss(before, NAVAL_COMBAT, ship, exchange(20, 20))
}

/// Predicts the identifier of the Task Force that the next assembly creates.
fn next_task_force_id(world: &WorldState) -> String {
    let task_force_id = world.clone().allocate_task_force_id().expect("next id");
    task_force_id.as_str().to_owned()
}

/// Checks that assembly moves the ships to sea without fuel cost and without movement left.
#[test]
fn assembled_task_force_is_at_sea_and_spent() {
    let mut world = uk_turn();
    dock_ship(&mut world, "frigate", "destroyer", "uk", DOVER);
    let task_force = next_task_force_id(&world);
    let (after, outcome) = execute(&world, &assemble(DOVER, &["frigate"], at(3, 1)));

    let assembled = task_force_state(&after, &task_force);
    assert_eq!(assembled.sea_hex, hex(at(3, 1)));
    assert_eq!(assembled.owner_nation, nation("uk"));
    assert_eq!(readiness(&after, &task_force), (0, true));
    assert_eq!(fuel(&after, "uk"), 100);
    assert!(after.entities().port_ships.is_empty());
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that a hostile fleet waiting off the port, unseen or not, is fought at once.
#[test]
fn assembly_into_a_hostile_fleet_fights_at_distance_zero() {
    let world = world_with_waiting_fleet("germany");
    let task_force = next_task_force_id(&world);
    let (after, outcome) = execute(&world, &assemble(DOVER, &["frigate"], at(3, 2)));

    assert_eq!(
        ship_at_sea(&after, "waiting", "waiting_ship").hp_bps,
        hp_after_even_exchange(&world, "waiting_ship")
    );
    assert_eq!(
        ship_at_sea(&after, &task_force, "frigate").hp_bps,
        hp_after_even_exchange(&world, "frigate")
    );
    assert_eq!(readiness(&after, &task_force), (0, true));
    // The attack costs ceil(3 / 2) = 2 fuel.
    assert_eq!(fuel(&after, "uk"), 98);
    assert!(revealed_hexes(&after, "allies").contains(&hex(at(3, 2))));
    assert_eq!(revealed_hexes(&after, "axis"), [hex(at(3, 2))]);
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(3, 2));
}

/// Checks that a Task Force sunk at once by a waiting fleet is a result, not an error: attack
/// 20 x 10_000 on durability 20 x 100 reaches the limit of 8_000.
#[test]
fn assembled_task_force_can_be_sunk_by_a_waiting_fleet() {
    let mut world = world_with_waiting_fleet("germany");
    world
        .set_port_ship_hp_and_xp(&slug("frigate"), 100, VeterancyXp::ZERO, None)
        .expect("damage ship");
    let task_force = next_task_force_id(&world);
    let (after, outcome) = execute(&world, &assemble(DOVER, &["frigate"], at(3, 2)));
    assert!(
        !after
            .entities()
            .task_forces
            .contains_key(task_force.as_str())
    );
    assert!(!after.entities().port_ships.contains_key("frigate"));
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(3, 2));
}

/// Checks that neither a neutral nor a friendly fleet affects assembly in its hex (INV-5).
#[test]
fn assembly_beside_a_neutral_or_friendly_fleet_has_no_side_effects() {
    let neutral = world_with_waiting_fleet("usa");
    let mut friendly = neutral.clone();
    usa_enters_war(&mut friendly);
    for (label, world) in [("neutral", neutral), ("friendly", friendly)] {
        let (after, outcome) = execute(&world, &assemble(DOVER, &["frigate"], at(3, 2)));
        assert_eq!(after.entities().task_forces.len(), 2, "{label}");
        assert_eq!(
            ship_at_sea(&after, "waiting", "waiting_ship").hp_bps,
            10_000,
            "{label}"
        );
        assert_eq!(fuel(&after, "uk"), 100, "{label}");
        assert_eq!(outcome, NavalAirOutcome::default(), "{label}");
    }
}

/// Checks that docking needs no movement points and keeps each ship's condition.
#[test]
fn disbanded_ships_are_docked_with_their_condition() {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "squadron",
        "uk",
        at(3, 2),
        &[("frigate", "destroyer")],
    );
    set_ship_hp_and_experience(&mut world, "squadron", "frigate", 7_000, 2_500);
    world
        .set_task_force_mp_and_acted(&slug("squadron"), 0, false)
        .expect("use up movement");
    let (after, _) = execute(&world, &disband("squadron", DOVER));

    assert!(after.entities().task_forces.is_empty());
    let docked = &after.entities().port_ships["frigate"];
    assert_eq!(docked.port_hex, hex(DOVER));
    assert_eq!((docked.hp_bps, docked.veterancy.get()), (7_000, 2_500));
}

/// Checks movement points and fuel of a mixed fleet, which sails at its slowest ship's speed.
#[test]
fn sailing_costs_one_point_per_hex_and_fuel_per_ship() {
    let mut world = uk_turn();
    let ships = [("frigate", "destroyer"), ("warspite", "battleship")];
    place_task_force(&mut world, "squadron", "uk", at(5, 2), &ships);
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2), at(7, 2)]));

    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(7, 2)));
    // Full speed is the battleship's 4 knots: 4 - 2 = 2 points are left.
    assert_eq!(readiness(&after, "squadron"), (2, false));
    // Destroyer ceil(3 x 2 / 4) = 2, battleship ceil(6 x 2 / 4) = 3.
    assert_eq!(fuel(&after, "uk"), 95);
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that friendly Task Forces may share a hex.
#[test]
fn sailing_into_a_friendly_fleet_shares_the_hex() {
    let mut world = world_with_destroyer();
    place_task_force(
        &mut world,
        "canadians",
        "canada",
        at(6, 2),
        &[("haida", "destroyer")],
    );
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2)]));
    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(6, 2)));
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that passing a neutral fleet goes unnoticed (INV-5).
#[test]
fn sailing_through_a_neutral_fleet_emits_nothing() {
    let mut world = world_with_destroyer();
    place_neutral_destroyer(&mut world, at(6, 2));
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2), at(7, 2)]));
    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(7, 2)));
    assert_eq!(revealed_hexes(&after, "allies"), []);
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks that ending a move on a neutral fleet is reported as contact without combat (INV-5).
#[test]
fn stopping_at_a_neutral_fleet_reports_contact_without_combat() {
    let mut world = world_with_destroyer();
    place_neutral_destroyer(&mut world, at(6, 2));
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2)]));

    let contact = AnnotatedDomainEvent {
        event: DomainEvent::NonCombatSeaContact {
            task_force_id: slug("squadron"),
            halted_hex: at(6, 2),
            neutral_hex: at(6, 2),
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: Some(slug("allies")),
            contacted_entity_side: None,
        },
    };
    assert_eq!(outcome.events, [contact]);
    assert!(outcome.combat_reports.is_empty());
    assert_eq!(revealed_hexes(&after, "allies"), [hex(at(6, 2))]);
    assert_eq!(readiness(&after, "squadron"), (5, false));
    assert!(!after.diplomacy_weather().major_powers["usa"].belligerent);
}

/// Checks that an unseen hostile fleet halts the move one hex short and is fought.
#[test]
fn unseen_hostile_fleet_halts_the_move_and_is_fought() {
    let mut world = world_with_destroyer();
    place_german_destroyer(&mut world, at(7, 2));
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2), at(7, 2), at(8, 2)]));

    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(6, 2)));
    assert_eq!(readiness(&after, "squadron"), (0, true));
    // One step costs ceil(3 x 1 / 6) = 1 and the engagement ceil(3 / 2) = 2 fuel.
    assert_eq!(fuel(&after, "uk"), 97);
    assert_eq!(
        ship_at_sea(&after, "hunters", "z_1").hp_bps,
        hp_after_even_exchange(&world, "z_1")
    );
    assert_eq!(
        ship_at_sea(&after, "squadron", "frigate").hp_bps,
        hp_after_even_exchange(&world, "frigate")
    );
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(7, 2));
}

/// Checks that a moving Task Force sunk by an unseen fleet is a result, not an error.
#[test]
fn moving_task_force_can_be_sunk_by_an_unseen_fleet() {
    let mut world = world_with_destroyer();
    place_german_destroyer(&mut world, at(6, 2));
    set_ship_hp_and_experience(&mut world, "squadron", "frigate", 100, 0);
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2)]));
    assert!(!after.entities().task_forces.contains_key("squadron"));
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(6, 2));
}

/// Checks that a neutral fleet hides no enemy: the move halts and all hostile fleets in the hex are
/// fought, but not the neutral one (INV-5).
#[test]
fn contact_fights_every_hostile_fleet_beside_a_neutral_one() {
    let mut world = world_with_destroyer();
    place_neutral_destroyer(&mut world, at(6, 2));
    place_german_destroyer(&mut world, at(6, 2));
    place_german_submarine(&mut world, at(6, 2));
    let (after, _) = execute(&world, &sail("squadron", &[at(6, 2)]));

    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(5, 2)));
    let destroyer = ship_at_sea(&after, "hunters", "z_1");
    assert_eq!(destroyer.hp_bps, hp_after_even_exchange(&world, "z_1"));
    // The destroyer's asw 30 on the submarine's 10.
    let submarine_loss = ship_loss(&world, NAVAL_COMBAT, "u_1", exchange(30, 10));
    let submarine = ship_at_sea(&after, "wolfpack", "u_1");
    assert_eq!(submarine.hp_bps, 10_000 - submarine_loss);
    assert_eq!(ship_at_sea(&after, "americans", "reuben").hp_bps, 10_000);
}

/// Checks that a move halted by an enemy ahead still reports the neutral fleet it halts beside
/// (INV-5).
#[test]
fn move_halted_beside_a_neutral_fleet_reports_combat_and_neutral_contact() {
    let mut world = world_with_destroyer();
    place_neutral_destroyer(&mut world, at(6, 2));
    place_german_destroyer(&mut world, at(7, 2));
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2), at(7, 2)]));

    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(6, 2)));
    only_report(&outcome.combat_reports, CombatDomain::Naval, at(7, 2));
    let contact = AnnotatedDomainEvent {
        event: DomainEvent::NonCombatSeaContact {
            task_force_id: slug("squadron"),
            halted_hex: at(6, 2),
            neutral_hex: at(6, 2),
        },
        attribution: EventAttribution {
            former_facility_owner_side: None,
            moving_entity_side: Some(slug("allies")),
            contacted_entity_side: None,
        },
    };
    assert_eq!(outcome.events, [contact]);
}

/// Checks that contact reveals each side's hex to the other side.
#[test]
fn contact_reveals_both_fleets() {
    let mut world = world_with_destroyer();
    place_german_destroyer(&mut world, at(6, 2));
    let (after, _) = execute(&world, &sail("squadron", &[at(6, 2)]));
    assert_eq!(task_force_state(&after, "squadron").sea_hex, hex(at(5, 2)));
    assert_eq!(revealed_hexes(&after, "allies"), [hex(at(6, 2))]);
    assert_eq!(revealed_hexes(&after, "axis"), [hex(at(5, 2))]);
}

/// Checks that a fleet too short of fuel to fight pays what is left instead of being refused.
#[test]
fn contact_charges_only_the_fuel_that_remains() {
    let mut world = world_with_destroyer();
    place_german_destroyer(&mut world, at(7, 2));
    // Three steps cost ceil(3 x 3 / 6) = 2. One step costs 1, which leaves 1 of the 2 to fight.
    set_fuel(&mut world, "uk", 2);
    let (after, outcome) = execute(&world, &sail("squadron", &[at(6, 2), at(7, 2), at(8, 2)]));
    assert_eq!(fuel(&after, "uk"), 0);
    assert_eq!(outcome.combat_reports.len(), 1);
}
