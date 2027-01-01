//! Close air support and shore bombardment for ground attacks (design section 2.7.4; G-5, INV-5,
//! INV-8).

mod common;

use common::exchange::{AIR_COMBAT, AIR_DEFENSE_FIRE, exchange, wing_loss};
use common::forces::{
    fuel, leave_stale_support, only_report, place_battery, place_beach_support, place_interceptor,
    place_mixed_batteries, place_task_force, place_wing_on_mission, readiness,
    set_ship_hp_and_experience, set_weather, set_wing_strength_and_experience, wing_state,
};
use common::scenario::{
    DANZIG, DOVER, EMDEN, GERMAN_BEACH, KIEL, UK_BEACH, at, hex, slug, uk_turn, usa_enters_war,
};
use fog_of_war::CombatDomain;
use naval_and_air_ops::{
    NavalAirOutcome, clear_ground_attack_support, resolve_ground_attack_support,
};
use sim_core::{
    ActiveAirDirectiveKind, CombatSupportInput, HexCoord, PlayableSide, WeatherState, WorldState,
};

/// Places a battleship Task Force next to the German beach.
fn place_battleship(world: &mut WorldState, task_force: &str, owner: &str, sea_hex: HexCoord) {
    let ship = format!("{task_force}_ship");
    place_task_force(world, task_force, owner, sea_hex, &[(&ship, "battleship")]);
}

/// Resolves support against the German beach.
fn support_beach_attack(world: &mut WorldState) -> NavalAirOutcome {
    resolve_ground_attack_support(world, hex(GERMAN_BEACH)).expect("support resolves")
}

/// Returns `(CAS bonus, CAS penalty, bombardment bonus, bombardment penalty)`, if support is set.
fn support_bonuses(world: &WorldState) -> Option<(i32, i32, i32, i32)> {
    let support = world.turn_meta().combat_support.as_ref()?;
    Some((
        support.cas_attack_bonus_bps,
        support.cas_defense_penalty_bps,
        support.shore_bombardment_attack_bonus_bps,
        support.shore_bombardment_defense_penalty_bps,
    ))
}

/// Checks both contributions and that a bombarding fleet spends nothing.
#[test]
fn support_combines_air_and_naval_bonuses() {
    let mut world = uk_turn();
    place_beach_support(&mut world, "bomber_1");
    place_battleship(&mut world, "gunline", "uk", at(26, 3));
    let outcome = support_beach_attack(&mut world);
    let expected = CombatSupportInput {
        target_hex: hex(GERMAN_BEACH),
        attacker_side: PlayableSide::Allies,
        // Yield 40 x 100, and half of it.
        cas_attack_bonus_bps: 4_000,
        cas_defense_penalty_bps: 2_000,
        // Surface attack 60 x 50, and half of it.
        shore_bombardment_attack_bonus_bps: 3_000,
        shore_bombardment_defense_penalty_bps: 1_500,
        supporting_air_wings: [slug("bomber_1")].into(),
        supporting_task_forces: [slug("gunline")].into(),
    };
    assert_eq!(world.turn_meta().combat_support, Some(expected));
    assert_eq!(
        (fuel(&world, "uk"), readiness(&world, "gunline")),
        (100, (4, false))
    );
    assert_eq!(outcome, NavalAirOutcome::default());
}

/// Checks both limits, with an ally at war adding the second battleship.
#[test]
fn support_bonuses_are_limited() {
    let mut world = uk_turn();
    usa_enters_war(&mut world);
    for wing in ["bomber_1", "bomber_2"] {
        place_beach_support(&mut world, wing);
    }
    place_battleship(&mut world, "gunline", "uk", at(26, 3));
    place_battleship(&mut world, "american_gunline", "usa", at(26, 4));
    support_beach_attack(&mut world);
    // 80 x 100 = 8_000 is limited to 5_000, and 120 x 50 = 6_000 to 4_000.
    assert_eq!(support_bonuses(&world), Some((5_000, 2_500, 4_000, 2_000)));
}

/// Checks that coastal guns and lost hit points weaken a bombardment, and that halving floors.
#[test]
fn coastal_guns_and_damage_weaken_bombardment() {
    let mut world = uk_turn();
    place_battleship(&mut world, "gunline", "uk", at(26, 3));
    // Only the two German batteries on the beach count: 12 + 8 = 20.
    place_mixed_batteries(&mut world);
    // (60 x 0.735 - 20) x 50 = (44.1 - 20) x 50 = 1_205, and half of it is 602.5.
    set_ship_hp_and_experience(&mut world, "gunline", "gunline_ship", 7_350, 0);
    support_beach_attack(&mut world);
    assert_eq!(support_bonuses(&world), Some((0, 0, 1_205, 602)));
}

/// Checks the forces that contribute nothing, which also clears support left from earlier.
#[test]
fn support_is_cleared_when_nothing_contributes() {
    let sea_hex = at(26, 3);
    let mut submarine = uk_turn();
    place_task_force(
        &mut submarine,
        "pack",
        "uk",
        sea_hex,
        &[("sub_1", "submarine")],
    );
    let mut outgunned = uk_turn();
    place_battleship(&mut outgunned, "gunline", "uk", sea_hex);
    place_battery(&mut outgunned, "battery", "germany", GERMAN_BEACH, (0, 60));
    let mut neutral = uk_turn();
    place_battleship(&mut neutral, "gunline", "usa", sea_hex);
    let mut distant = uk_turn();
    place_battleship(&mut distant, "gunline", "uk", at(25, 3));
    let mut wing_elsewhere = uk_turn();
    let support = ActiveAirDirectiveKind::CloseAirSupport;
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    place_wing_on_mission(&mut wing_elsewhere, bomber, support, (EMDEN, 0));
    let mut wing_next_door = uk_turn();
    place_wing_on_mission(&mut wing_next_door, bomber, support, (KIEL, 0));
    let mut neutral_wing = uk_turn();
    let liberator = ("liberator_1", "bomber", "usa", DOVER);
    place_wing_on_mission(&mut neutral_wing, liberator, support, (GERMAN_BEACH, 0));
    for (label, mut world) in [
        ("submarines do not bombard", submarine),
        ("coastal guns match the fleet", outgunned),
        ("neutral fleet", neutral),
        ("fleet two hexes away", distant),
        ("wing covers another hex", wing_elsewhere),
        ("wing covers only the hex next to it", wing_next_door),
        ("neutral wing", neutral_wing),
    ] {
        leave_stale_support(&mut world);
        support_beach_attack(&mut world);
        assert_eq!(world.turn_meta().combat_support, None, "{label}");
    }
}

/// Checks that a wing supports the whole of its sector, here from its centre one hex away in Kiel,
/// and that an ally at war supports too.
#[test]
fn sector_and_allied_wings_support_the_attack() {
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    for (label, owner, sector) in [
        ("off centre", "uk", (KIEL, 1)),
        ("ally at war", "usa", (GERMAN_BEACH, 0)),
    ] {
        let mut world = uk_turn();
        usa_enters_war(&mut world);
        let bomber = ("bomber_1", "bomber", owner, DOVER);
        place_wing_on_mission(&mut world, bomber, mission, sector);
        support_beach_attack(&mut world);
        // Yield 40 x 100, and half of it.
        let expected = Some((4_000, 2_000, 0, 0));
        assert_eq!(support_bonuses(&world), expected, "{label}");
    }
}

/// Checks that surface ships and carriers bombard, but not a submarine sailing with them.
#[test]
fn every_surface_ship_of_a_mixed_fleet_bombards() {
    let mut world = uk_turn();
    let ships = [
        ("frigate", "destroyer"),
        ("eagle", "carrier"),
        ("sub_1", "submarine"),
    ];
    place_task_force(&mut world, "squadron", "uk", at(26, 3), &ships);
    support_beach_attack(&mut world);
    // (20 + 40) x 50, and half of it.
    assert_eq!(support_bonuses(&world), Some((0, 0, 3_000, 1_500)));
}

/// Checks that a storm at the fleet or at the target stops bombardment. The fleet lies in the
/// eastern weather zone and Danzig in the inland one.
#[test]
fn storm_at_either_hex_stops_bombardment() {
    let mut clear = uk_turn();
    place_battleship(&mut clear, "gunline", "uk", at(27, 0));
    for zone in ["east", "inland"] {
        let mut stormy = clear.clone();
        set_weather(&mut stormy, zone, WeatherState::RoughSeasStorm);
        resolve_ground_attack_support(&mut stormy, hex(DANZIG)).expect("support resolves");
        assert_eq!(support_bonuses(&stormy), None, "{zone}");
    }
    resolve_ground_attack_support(&mut clear, hex(DANZIG)).expect("support resolves");
    assert_eq!(support_bonuses(&clear), Some((0, 0, 3_000, 1_500)));
}

/// Checks that a storm at the airfield or the target grounds close air support and that mud at
/// either weakens it. Dover lies in the western weather zone and the beach in the eastern one.
#[test]
fn weather_at_either_hex_limits_close_air_support() {
    let mut clear = uk_turn();
    place_beach_support(&mut clear, "bomber_1");
    // Yield 40 x 0.6 = 24 in mud, x 100, and half of it.
    let muddy = Some((2_400, 1_200, 0, 0));
    for (zone, weather, expected) in [
        ("west", WeatherState::SnowBlizzard, None),
        ("east", WeatherState::RoughSeasStorm, None),
        ("west", WeatherState::MudRain, muddy),
        ("east", WeatherState::MudRain, muddy),
    ] {
        let mut world = clear.clone();
        set_weather(&mut world, zone, weather);
        support_beach_attack(&mut world);
        assert_eq!(support_bonuses(&world), expected, "{weather:?} in {zone}");
    }
}

/// Checks that wings fly one joint sortie against an interceptor and that only the survivor
/// supports the attack.
#[test]
fn intercepted_joint_sortie_supports_with_its_survivor() {
    let mut world = uk_turn();
    place_beach_support(&mut world, "bomber_1");
    place_beach_support(&mut world, "bomber_2");
    set_wing_strength_and_experience(&mut world, "bomber_2", 200, 0);
    place_interceptor(&mut world);
    let before = world.clone();
    support_beach_attack(&mut world);

    // Interceptor 30 x 10_000 on 20 x (10_000 + 200) costs each bomber more than 200; both
    // bombers' 10 x (10_000 + 200) hit the interceptor's 30 x 10_000.
    let loss = |wing, totals| wing_loss(&before, AIR_COMBAT, wing, totals);
    let remaining = 10_000 - loss("bomber_1", exchange(30 * 10_000, 20 * 10_200));
    let interceptor_loss = loss("jagd_1", exchange(10 * 10_200, 30 * 10_000));
    assert_eq!(wing_state(&world, "bomber_1").strength_bps, remaining);
    assert_eq!(
        wing_state(&world, "jagd_1").strength_bps,
        10_000 - interceptor_loss
    );
    assert!(!world.entities().air_wings.contains_key("bomber_2"));

    // Yield 40 x remaining strength, floored, x 100, and half of it.
    let bonus = 40 * i32::from(remaining) / 10_000 * 100;
    assert_eq!(support_bonuses(&world), Some((bonus, bonus / 2, 0, 0)));
    let support = world
        .turn_meta()
        .combat_support
        .as_ref()
        .expect("support is set");
    assert_eq!(support.supporting_air_wings, [slug("bomber_1")].into());
}

/// Checks that supporting two attacks exposes the wing to anti-aircraft fire twice.
#[test]
fn close_air_support_takes_fire_at_each_attack() {
    let mut world = uk_turn();
    place_beach_support(&mut world, "bomber_1");
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let mut strength = 10_000;
    for attack in ["first", "second"] {
        // Battery 10 at full strength on the bomber's 20 at its current strength.
        let fire = exchange(10 * 10_000, 20 * u128::from(strength));
        strength -= wing_loss(&world, AIR_DEFENSE_FIRE, "bomber_1", fire);
        let outcome = support_beach_attack(&mut world);
        assert_eq!(
            wing_state(&world, "bomber_1").strength_bps,
            strength,
            "{attack}"
        );
        // Yield 40 x strength, floored, x 100.
        let bonus = 40 * i32::from(strength) / 10_000 * 100;
        assert_eq!(
            support_bonuses(&world),
            Some((bonus, bonus / 2, 0, 0)),
            "{attack}"
        );
        only_report(&outcome.combat_reports, CombatDomain::Air, GERMAN_BEACH);
        clear_ground_attack_support(&mut world);
        world.advance_action_seq().expect("the attack is over");
    }
}

/// Checks that a battery on a friendly hex holds its fire when a wing supports an attack there
/// (INV-5).
#[test]
fn friendly_battery_does_not_fire_on_close_air_support() {
    let mut world = uk_turn();
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(&mut world, bomber, mission, (UK_BEACH, 0));
    place_battery(&mut world, "battery", "uk", UK_BEACH, (10, 0));
    let outcome =
        resolve_ground_attack_support(&mut world, hex(UK_BEACH)).expect("support resolves");
    assert!(outcome.combat_reports.is_empty());
    assert_eq!(wing_state(&world, "bomber_1").strength_bps, 10_000);
    // Yield 40 x 100, and half of it.
    assert_eq!(support_bonuses(&world), Some((4_000, 2_000, 0, 0)));
}

/// Checks that clearing removes support after an attack (INV-8).
#[test]
fn cleared_support_is_gone() {
    let mut world = uk_turn();
    place_battleship(&mut world, "gunline", "uk", at(26, 3));
    support_beach_attack(&mut world);
    clear_ground_attack_support(&mut world);
    assert_eq!(world.turn_meta().combat_support, None);
}
