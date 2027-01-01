//! Naval attacks and the exchange formula (design sections 2.3.3, 2.3.4 and 2.5; G-3, INV-4,
//! INV-5, INV-6).

mod common;

use common::actions::naval_attack;
use common::exchange::{NAVAL_COMBAT, exchange, ship_loss};
use common::forces::{
    fuel, only_report, place_embarked_unit, place_german_submarine, place_neutral_destroyer,
    place_task_force, readiness, refit_ship, revealed_hexes, set_ship_hp_and_experience,
    ship_at_sea, task_force_state,
};
use common::scenario::{at, give_turn_to_germany, hex, nation, slug, uk_turn};
use common::session::{execute, run_in_session};
use fog_of_war::{
    CombatDomain, CombatParticipantRef, FowSession, RawCombatParticipant, RawCombatReport,
};
use sim_core::{HexCoord, WorldState};

/// Where the UK fleet starts.
const UK_POSITION: HexCoord = at(10, 2);
/// Where the German fleet starts, next to the UK fleet.
const GERMAN_POSITION: HexCoord = at(11, 2);
/// Where a UK carrier launches a strike on the German fleet from distance `3`.
const LONG_RANGE_POSITION: HexCoord = at(8, 2);

/// Starts the UK turn with a UK fleet `home_fleet` next to a German fleet `high_seas_fleet`.
fn world_with_fleets(uk_ships: &[(&str, &str)], german_ships: &[(&str, &str)]) -> WorldState {
    let mut world = uk_turn();
    place_task_force(&mut world, "home_fleet", "uk", UK_POSITION, uk_ships);
    place_task_force(
        &mut world,
        "high_seas_fleet",
        "germany",
        GERMAN_POSITION,
        german_ships,
    );
    world
}

/// Returns the hit points of a ship of the UK fleet.
fn uk_hp(world: &WorldState, ship: &str) -> u16 {
    ship_at_sea(world, "home_fleet", ship).hp_bps
}

/// Returns the hit points of a ship of the German fleet.
fn german_hp(world: &WorldState, ship: &str) -> u16 {
    ship_at_sea(world, "high_seas_fleet", ship).hp_bps
}

/// Lists what the defender lost for good in an engagement.
fn destroyed_defenders(report: &RawCombatReport) -> Vec<&CombatParticipantRef> {
    let destroyed = report.defender_destroyed.iter();
    destroyed.map(|entry| &entry.participant).collect()
}

/// Checks that hostile Task Forces in one hex fight as one fleet, with submarines hit by `asw`
/// and all other ships by `surface_attack`.
#[test]
fn mixed_fleets_exchange_fire_by_target_group() {
    let uk_ships = [("frigate", "destroyer"), ("warspite", "battleship")];
    let mut world = world_with_fleets(&uk_ships, &[("bismarck", "battleship")]);
    place_german_submarine(&mut world, GERMAN_POSITION);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));

    let loss = |ship, totals| ship_loss(&world, NAVAL_COMBAT, ship, totals);
    // UK surface attack 20 + 60 = 80 on the battleship's 50 x 200 / 100 = 100.
    assert_eq!(
        german_hp(&after, "bismarck"),
        10_000 - loss("bismarck", exchange(80, 100))
    );
    // UK asw 30 + 0 = 30 on the submarine's 10.
    let submarine_loss = loss("u_1", exchange(30, 10));
    assert_eq!(
        ship_at_sea(&after, "wolfpack", "u_1").hp_bps,
        10_000 - submarine_loss
    );
    // German surface attack 60 + 40 = 100 on 20 + 100 = 120, with one draw for each target.
    assert_eq!(
        uk_hp(&after, "frigate"),
        10_000 - loss("frigate", exchange(100, 120))
    );
    assert_eq!(
        uk_hp(&after, "warspite"),
        10_000 - loss("warspite", exchange(100, 120))
    );
}

/// Checks that current hit points and each experience level scale attack and durability.
#[test]
fn hit_points_and_experience_scale_the_exchange() {
    for (level, experience, multiplier) in [
        ("Green", 0, 10_000),
        ("Regular", 2_000, 10_500),
        ("Seasoned", 4_000, 11_000),
        ("Veteran", 6_000, 11_500),
        ("Elite", 8_000, 12_000),
    ] {
        let mut world = world_with_fleets(&[("frigate", "destroyer")], &[("z_1", "destroyer")]);
        set_ship_hp_and_experience(&mut world, "home_fleet", "frigate", 6_000, experience);
        let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));

        // Both destroyers have 20 attack and 20 durability; the German one is full-strength Green.
        let (uk_scale, german_scale) = (6_000 * multiplier, 10_000 * 10_000);
        let loss = |ship, totals| ship_loss(&world, NAVAL_COMBAT, ship, totals);
        let german_loss = loss("z_1", exchange(20 * uk_scale, 20 * german_scale));
        let uk_loss = loss("frigate", exchange(20 * german_scale, 20 * uk_scale));
        assert_eq!(german_hp(&after, "z_1"), 10_000 - german_loss, "{level}");
        assert_eq!(uk_hp(&after, "frigate"), 6_000 - uk_loss, "{level}");
    }
}

/// Checks the largest loss, the smallest loss, and that an unarmed fleet causes none.
#[test]
fn losses_stay_within_their_limits() {
    // Attack 60 on durability 5 x 150 / 100 = 7.5 would cost about 16_000.
    let strong = world_with_fleets(&[("warspite", "battleship")], &[("tanker", "transport")]);
    let (after, _) = execute(&strong, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(german_hp(&after, "tanker"), 10_000 - 8_000);
    assert_eq!(uk_hp(&after, "warspite"), 10_000);

    // Attack 20 x 200 on durability 100 x 10_000 would cost about 8.
    let mut weak = world_with_fleets(&[("frigate", "destroyer")], &[("bismarck", "battleship")]);
    set_ship_hp_and_experience(&mut weak, "home_fleet", "frigate", 200, 0);
    let (after, _) = execute(&weak, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(german_hp(&after, "bismarck"), 10_000 - 100);
}

/// Checks that a ship without armor is hit as if it had 1 armor.
#[test]
fn unarmored_ship_counts_as_having_one_armor() {
    let mut world = world_with_fleets(&[("frigate", "destroyer")], &[("lighter", "barge")]);
    set_ship_hp_and_experience(&mut world, "home_fleet", "frigate", 1_000, 0);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    // Attack 20 x 1_000 on durability 1 x 100 / 100 x 10_000 stays below the limit of 8_000.
    let loss = ship_loss(
        &world,
        NAVAL_COMBAT,
        "lighter",
        exchange(20 * 1_000, 10_000),
    );
    assert_eq!(german_hp(&after, "lighter"), 10_000 - loss);
}

/// Checks that an attack spends fuel and the attacker's turn but not the defender's readiness.
#[test]
fn attack_spends_the_attacker_and_leaves_the_defender_ready() {
    let uk_ships = [("frigate", "destroyer"), ("warspite", "battleship")];
    let world = world_with_fleets(&uk_ships, &[("z_1", "destroyer")]);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(readiness(&after, "home_fleet"), (0, true));
    // Destroyer ceil(3 / 2) = 2, battleship ceil(6 / 2) = 3.
    assert_eq!(fuel(&after, "uk"), 95);
    assert_eq!(readiness(&after, "high_seas_fleet"), (6, false));
}

/// Checks that survivors on both sides gain experience.
#[test]
fn survivors_of_an_engagement_gain_experience() {
    let world = world_with_fleets(&[("frigate", "destroyer")], &[("z_1", "destroyer")]);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(
        ship_at_sea(&after, "home_fleet", "frigate").veterancy.get(),
        250
    );
    assert_eq!(
        ship_at_sea(&after, "high_seas_fleet", "z_1")
            .veterancy
            .get(),
        250
    );
}

/// Checks that an adjacent attack shows the attacker's hex to the defenders.
#[test]
fn adjacent_attack_reveals_the_attacker() {
    let world = world_with_fleets(&[("frigate", "destroyer")], &[("z_1", "destroyer")]);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(revealed_hexes(&after, "axis"), [hex(UK_POSITION)]);
}

/// Checks that an attack on a hex without hostile ships is a search, even past a neutral fleet
/// (INV-5).
#[test]
fn attack_without_a_hostile_target_only_searches_the_hex() {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "home_fleet",
        "uk",
        UK_POSITION,
        &[("frigate", "destroyer")],
    );
    place_neutral_destroyer(&mut world, GERMAN_POSITION);
    let (after, outcome) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(revealed_hexes(&after, "allies"), [hex(GERMAN_POSITION)]);
    assert_eq!(
        (fuel(&after, "uk"), readiness(&after, "home_fleet")),
        (98, (0, true))
    );
    assert_eq!(ship_at_sea(&after, "americans", "reuben").hp_bps, 10_000);
    assert!(outcome.combat_reports.is_empty());
}

/// Checks that a neutral fleet sharing the target hex takes no damage (INV-5).
#[test]
fn neutral_fleet_beside_the_target_is_not_hit() {
    let mut world = world_with_fleets(&[("frigate", "destroyer")], &[("z_1", "destroyer")]);
    place_neutral_destroyer(&mut world, GERMAN_POSITION);
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    assert_eq!(ship_at_sea(&after, "americans", "reuben").hp_bps, 10_000);
    let loss = ship_loss(&world, NAVAL_COMBAT, "z_1", exchange(20, 20));
    assert_eq!(german_hp(&after, "z_1"), 10_000 - loss);
}

/// Checks that only carriers fire beyond distance `1`, and that the attacker stays hidden.
#[test]
fn only_carriers_fire_at_long_range() {
    let mut world = uk_turn();
    let uk_ships = [("ark", "carrier"), ("frigate", "destroyer")];
    place_task_force(&mut world, "home_fleet", "uk", at(8, 2), &uk_ships);
    let german_ships = [("graf", "carrier"), ("bismarck", "battleship")];
    place_task_force(
        &mut world,
        "high_seas_fleet",
        "germany",
        GERMAN_POSITION,
        &german_ships,
    );
    let (after, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));

    // One carrier's 40 on 20 + 100 = 120, and one carrier's 40 on 20 + 20 = 40.
    let german_loss = ship_loss(&world, NAVAL_COMBAT, "bismarck", exchange(40, 120));
    let uk_loss = ship_loss(&world, NAVAL_COMBAT, "frigate", exchange(40, 40));
    assert_eq!(german_hp(&after, "bismarck"), 10_000 - german_loss);
    assert_eq!(uk_hp(&after, "frigate"), 10_000 - uk_loss);
    assert_eq!(revealed_hexes(&after, "axis"), []);
}

/// Returns the world after a UK carrier at `LONG_RANGE_POSITION` strikes the German fleet.
fn world_after_long_range_strike() -> WorldState {
    let mut world = uk_turn();
    for (fleet, owner, position, ship) in [
        ("home_fleet", "uk", LONG_RANGE_POSITION, "ark"),
        ("high_seas_fleet", "germany", GERMAN_POSITION, "graf"),
    ] {
        place_task_force(&mut world, fleet, owner, position, &[(ship, "carrier")]);
    }
    execute(&world, &naval_attack("home_fleet", GERMAN_POSITION)).0
}

/// Checks that a carrier strike that finds a fleet shows the target hex to the attacking side.
#[test]
fn long_range_strike_on_a_fleet_reveals_the_target_to_the_attacker() {
    let after = world_after_long_range_strike();
    assert_eq!(revealed_hexes(&after, "allies"), [hex(GERMAN_POSITION)]);
}

/// Checks that a carrier strike does not show its launch hex to the defending side.
#[test]
fn long_range_strike_keeps_the_launch_hex_hidden_from_the_defender() {
    let after = world_after_long_range_strike();
    let launch_hex = hex(LONG_RANGE_POSITION);
    assert!(!revealed_hexes(&after, "axis").contains(&launch_hex));
}

/// Checks that every ship fires at a fleet in the attacker's own hex.
#[test]
fn every_ship_fires_at_distance_zero() {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "home_fleet",
        "uk",
        UK_POSITION,
        &[("frigate", "destroyer")],
    );
    place_task_force(
        &mut world,
        "high_seas_fleet",
        "germany",
        UK_POSITION,
        &[("z_1", "destroyer")],
    );
    let (after, _) = execute(&world, &naval_attack("home_fleet", UK_POSITION));
    let loss = ship_loss(&world, NAVAL_COMBAT, "z_1", exchange(20, 20));
    assert_eq!(german_hp(&after, "z_1"), 10_000 - loss);
}

/// Checks that a sunk transport takes its passengers down and that the report lists every loss.
#[test]
fn sunk_fleet_is_removed_with_its_passengers() {
    let mut world = world_with_fleets(&[("frigate", "destroyer")], &[("tanker", "transport")]);
    place_embarked_unit(&mut world, "marines", "germany", "high_seas_fleet");
    set_ship_hp_and_experience(&mut world, "high_seas_fleet", "tanker", 50, 0);
    let (after, outcome) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));

    assert!(!after.entities().task_forces.contains_key("high_seas_fleet"));
    assert!(after.entities().ground_units.is_empty());
    let report = only_report(
        &outcome.combat_reports,
        CombatDomain::Naval,
        GERMAN_POSITION,
    );
    let destroyed = destroyed_defenders(report);
    for lost_entity in [
        CombatParticipantRef::TaskForce {
            id: slug("high_seas_fleet"),
        },
        CombatParticipantRef::Ship { id: slug("tanker") },
        CombatParticipantRef::GroundUnit {
            id: slug("marines"),
        },
    ] {
        assert!(destroyed.contains(&&lost_entity), "{lost_entity:?}");
    }
    assert_eq!(destroyed.len(), 3);
}

/// Checks that a fleet that loses one of two transports sails on with as many passengers as still
/// fit, and that the report lists the ship and the drowned unit but not the fleet (INV-4).
#[test]
fn partly_sunk_fleet_keeps_the_passengers_that_still_fit() {
    let transports = [("tanker_1", "transport"), ("tanker_2", "transport")];
    let mut world = world_with_fleets(&[("frigate", "destroyer")], &transports);
    let passengers = ["grenadiers", "jaegers", "pioneers"];
    for unit in passengers {
        place_embarked_unit(&mut world, unit, "germany", "high_seas_fleet");
    }
    // Attack 20 on durability 7.5 x 1.005 costs each transport between 4_500 and 6_200.
    set_ship_hp_and_experience(&mut world, "high_seas_fleet", "tanker_1", 50, 0);
    let (after, outcome) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));

    let fleet = task_force_state(&after, "high_seas_fleet");
    let remaining_ships: Vec<_> = fleet.ships.keys().map(|ship| ship.as_str()).collect();
    assert_eq!(remaining_ships, ["tanker_2"]);
    // The remaining transport has two berths.
    assert_eq!(fleet.embarked_ground_units.len(), 2);

    let sunk_ship = CombatParticipantRef::Ship {
        id: slug("tanker_1"),
    };
    let drowned_units = passengers
        .into_iter()
        .filter(|unit| !after.entities().ground_units.contains_key(*unit))
        .map(|unit| CombatParticipantRef::GroundUnit { id: slug(unit) });
    let expected: Vec<_> = std::iter::once(sunk_ship).chain(drowned_units).collect();
    let report = only_report(
        &outcome.combat_reports,
        CombatDomain::Naval,
        GERMAN_POSITION,
    );
    let destroyed = destroyed_defenders(report);
    for lost_entity in &expected {
        assert!(destroyed.contains(&lost_entity), "{lost_entity:?}");
    }
    assert_eq!(destroyed.len(), expected.len());
}

/// Checks sides, participants and losses of a naval combat report.
#[test]
fn naval_report_lists_sides_participants_and_losses() {
    let world = world_with_fleets(&[("frigate", "destroyer")], &[("z_1", "destroyer")]);
    let (_, outcome) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    let report = only_report(
        &outcome.combat_reports,
        CombatDomain::Naval,
        GERMAN_POSITION,
    );
    let fleet = |id: &str, owner, hex| RawCombatParticipant {
        participant: CombatParticipantRef::TaskForce { id: slug(id) },
        owner_nation: nation(owner),
        hex,
    };
    assert_eq!(
        (&report.attacker_side, &report.defender_side),
        (&slug("allies"), &slug("axis"))
    );
    assert_eq!(
        report.attacker_participants,
        [fleet("home_fleet", "uk", UK_POSITION)]
    );
    let defenders = [fleet("high_seas_fleet", "germany", GERMAN_POSITION)];
    assert_eq!(report.defender_participants, defenders);
    let loss = |ship| u32::from(ship_loss(&world, NAVAL_COMBAT, ship, exchange(20, 20)));
    assert_eq!(report.attacker_losses_bps, loss("frigate"));
    assert_eq!(report.defender_losses_bps, loss("z_1"));
}

/// Checks that either side attacking first gives every ship the same loss (INV-6).
#[test]
fn losses_do_not_depend_on_which_side_attacks() {
    let uk_ships = [("frigate", "destroyer"), ("warspite", "battleship")];
    let world = world_with_fleets(&uk_ships, &[("z_1", "destroyer"), ("u_1", "submarine")]);
    let mut german_world = world.clone();
    give_turn_to_germany(&mut german_world);
    let (uk_attack, _) = execute(&world, &naval_attack("home_fleet", GERMAN_POSITION));
    let german_order = naval_attack("high_seas_fleet", UK_POSITION);
    let (german_attack, _) = execute(&german_world, &german_order);
    for fleet in ["home_fleet", "high_seas_fleet"] {
        let ships_after = |world: &WorldState| world.entities().task_forces[fleet].ships.clone();
        assert_eq!(
            ships_after(&uk_attack),
            ships_after(&german_attack),
            "{fleet}"
        );
    }
}

/// Checks that a refitted destroyer fights with the stats of its own tier.
#[test]
fn refitted_ship_deals_more_damage() {
    let plain = world_with_fleets(&[("frigate", "destroyer")], &[("bismarck", "battleship")]);
    let mut refitted = plain.clone();
    refit_ship(&mut refitted, "home_fleet", "frigate");
    let order = naval_attack("home_fleet", GERMAN_POSITION);
    let plain_hp = german_hp(&execute(&plain, &order).0, "bismarck");
    let refitted_hp = german_hp(&execute(&refitted, &order).0, "bismarck");
    // The tier raises attack from 20 to 20 x 1.5 = 30.
    let loss = ship_loss(&refitted, NAVAL_COMBAT, "bismarck", exchange(30, 100));
    assert_eq!(refitted_hp, 10_000 - loss);
    assert!(refitted_hp < plain_hp);
}

/// Checks that two attacks on one target in one turn draw from different streams (INV-1).
#[test]
fn successive_engagements_use_different_draws() {
    let mut world = world_with_fleets(&[("frigate", "destroyer")], &[("bismarck", "battleship")]);
    place_task_force(
        &mut world,
        "second_fleet",
        "uk",
        UK_POSITION,
        &[("sloop", "destroyer")],
    );
    let mut session = FowSession::new(world.clone());
    run_in_session(&mut session, &naval_attack("home_fleet", GERMAN_POSITION));
    let between = session.world().clone();
    run_in_session(&mut session, &naval_attack("second_fleet", GERMAN_POSITION));

    let hp_between = german_hp(&between, "bismarck");
    let totals = exchange(20 * 10_000, 100 * u128::from(hp_between));
    let second_loss = ship_loss(&between, NAVAL_COMBAT, "bismarck", totals);
    assert_ne!(
        second_loss,
        ship_loss(&world, NAVAL_COMBAT, "bismarck", totals)
    );
    assert_eq!(
        german_hp(session.world(), "bismarck"),
        hp_between - second_loss
    );
}
