//! Rebasing, air missions and their fixed order (design sections 2.7.1 to 2.7.3; G-5, INV-5,
//! INV-7).

mod common;

use common::actions::{air_mission, rebase};
use common::exchange::{
    AIR_COMBAT, AIR_DEFENSE_FIRE, ANTI_SHIP_STRIKE, exchange, ship_loss, wing_loss,
};
use common::forces::{
    air_interdiction, assign_standing_mission, fuel, infra_damage, only_report, place_battery,
    place_german_destroyer, place_interceptor, place_mixed_batteries, place_neutral_destroyer,
    place_task_force, place_wing, place_wing_on_mission, refit_wing, revealed_hexes, set_fuel,
    set_owner, set_weather, set_wing_strength_and_experience, ship_at_sea, wing_state,
};
use common::scenario::{
    BERLIN, DOVER, EMDEN, GERMAN_BEACH, KIEL, LONDON, POSEN, UK_BEACH, at, german_turn, hex,
    nation, slug, uk_turn,
};
use common::session::{execute, run_in_session};
use fog_of_war::{CombatDomain, CombatParticipantRef, FowSession, RawCombatParticipant};
use sim_core::{
    ActiveAirDirective, ActiveAirDirectiveKind, AirDirectiveKind, HexId, NavalAirAction,
    WeatherState, WorldState,
};

/// Starts the UK turn with the rested bomber wing `bomber_1` in Dover.
fn world_with_bomber() -> WorldState {
    let mut world = uk_turn();
    place_wing(&mut world, "bomber_1", "bomber", "uk", DOVER);
    world
}

/// Returns what is left of a full-strength Green bomber that `jagd_1` intercepts alone: air attack
/// 30 on defense 20.
fn strength_after_interception(before: &WorldState) -> u16 {
    10_000 - wing_loss(before, AIR_COMBAT, "bomber_1", exchange(30, 20))
}

/// Lists the seven hexes within one hex of `(20, 2)`.
fn patrol_sector() -> [HexId; 7] {
    [
        (19, 1),
        (20, 1),
        (21, 1),
        (19, 2),
        (20, 2),
        (21, 2),
        (20, 3),
    ]
    .map(|(column, row)| hex(at(column, row)))
}

/// Orders `bomber_1` to patrol the sea around `(20, 2)`.
fn patrol_sea() -> NavalAirAction {
    air_mission("bomber_1", AirDirectiveKind::ReconNavalPatrol, at(20, 2), 1)
}

/// Orders `wing` to bomb the German beach.
fn bomb_beach(wing: &str) -> NavalAirAction {
    air_mission(wing, AirDirectiveKind::StrategicBombing, GERMAN_BEACH, 0)
}

/// Checks the price and effects of moving to another airfield.
#[test]
fn rebased_wing_moves_and_loses_its_mission() {
    let mut world = world_with_bomber();
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    assign_standing_mission(&mut world, "bomber_1", mission, GERMAN_BEACH, 1);
    let (after, _) = execute(&world, &rebase("bomber_1", LONDON));
    let bomber = wing_state(&after, "bomber_1");
    assert_eq!(
        (bomber.airfield_hex, &bomber.directive, bomber.has_acted),
        (hex(LONDON), &None, true)
    );
    // Rebasing costs ceil(6 / 2) = 3 fuel.
    assert_eq!(fuel(&after, "uk"), 97);
}

/// Checks that a mission is stored, paid for once, and spends the wing.
#[test]
fn assigned_mission_is_stored_and_paid() {
    let order = air_mission(
        "bomber_1",
        AirDirectiveKind::CloseAirSupport,
        GERMAN_BEACH,
        2,
    );
    let (after, outcome) = execute(&world_with_bomber(), &order);
    let stored = ActiveAirDirective {
        directive: ActiveAirDirectiveKind::CloseAirSupport,
        target_hex: hex(GERMAN_BEACH),
        radius_hexes: 2,
    };
    let bomber = wing_state(&after, "bomber_1");
    assert_eq!((&bomber.directive, bomber.has_acted), (&Some(stored), true));
    assert_eq!(fuel(&after, "uk"), 94);
    assert!(outcome.combat_reports.is_empty());
}

/// Checks that standing down is free and leaves a rested wing rested and a spent wing spent.
#[test]
fn standing_down_is_free_and_keeps_readiness() {
    let mission = ActiveAirDirective {
        directive: ActiveAirDirectiveKind::CloseAirSupport,
        target_hex: hex(GERMAN_BEACH),
        radius_hexes: 2,
    };
    for has_acted in [false, true] {
        let mut world = world_with_bomber();
        world
            .set_air_wing_directive(&slug("bomber_1"), Some(mission.clone()), has_acted)
            .expect("assign mission");
        set_fuel(&mut world, "uk", 0);
        let order = air_mission("bomber_1", AirDirectiveKind::StandDown, DOVER, 0);
        let (after, _) = execute(&world, &order);
        let bomber = wing_state(&after, "bomber_1");
        assert_eq!((&bomber.directive, bomber.has_acted), (&None, has_acted));
    }
}

/// Checks interception of bomber and escort together, then anti-aircraft fire on the bomber
/// alone, then bombing with the strength that is left.
#[test]
fn bombing_runs_interception_then_anti_aircraft_fire_then_effect() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let escort = ("fighter_1", "fighter", "uk", DOVER);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut world, escort, cover, (GERMAN_BEACH, 1));
    let (after, _) = execute(&world, &bomb_beach("bomber_1"));

    // Interceptor air attack 30 on 20 + 30 = 50; bomber and escort 10 + 30 = 40 on 30.
    let loss = |wing, totals| wing_loss(&world, AIR_COMBAT, wing, totals);
    let after_interception = 10_000 - loss("bomber_1", exchange(30, 50));
    assert_eq!(
        wing_state(&after, "fighter_1").strength_bps,
        10_000 - loss("fighter_1", exchange(30, 50))
    );
    assert_eq!(
        wing_state(&after, "jagd_1").strength_bps,
        10_000 - loss("jagd_1", exchange(40, 30))
    );
    // Battery 10 at full strength on the bomber's 20 at its remaining strength.
    let fire = exchange(10 * 10_000, 20 * u128::from(after_interception));
    let remaining = after_interception - wing_loss(&world, AIR_DEFENSE_FIRE, "bomber_1", fire);
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, remaining);
    // Yield 40 x remaining strength, then half of it as damage.
    let bombing_yield = 40 * u32::from(remaining) / 10_000;
    assert_eq!(
        u32::from(infra_damage(&after, GERMAN_BEACH)),
        bombing_yield / 2
    );
}

/// Checks that surviving interception and anti-aircraft fire counts as one engagement.
#[test]
fn wing_gains_experience_once_per_mission() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let (after, _) = execute(&world, &bomb_beach("bomber_1"));
    assert_eq!(wing_state(&after, "bomber_1").veterancy.get(), 250);
    assert_eq!(wing_state(&after, "jagd_1").veterancy.get(), 250);
}

/// Checks that only batteries on the target hex that are friendly to its owner fire.
#[test]
fn only_the_target_owners_batteries_on_the_hex_fire() {
    let mut world = world_with_bomber();
    place_mixed_batteries(&mut world);
    let (after, _) = execute(&world, &bomb_beach("bomber_1"));
    // The two German batteries on the beach: 10 + 5 on defense 20.
    let loss = wing_loss(&world, AIR_DEFENSE_FIRE, "bomber_1", exchange(15, 20));
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, 10_000 - loss);
}

/// Checks that experience scales a wing's air attack and defense.
#[test]
fn experience_scales_an_interception() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    // Seasoned multiplies by 1.1.
    set_wing_strength_and_experience(&mut world, "bomber_1", 10_000, 4_000);
    let (after, _) = execute(&world, &bomb_beach("bomber_1"));
    let loss = |wing, totals| wing_loss(&world, AIR_COMBAT, wing, totals);
    let bomber_loss = loss("bomber_1", exchange(30 * 10_000, 20 * 11_000));
    let interceptor_loss = loss("jagd_1", exchange(10 * 11_000, 30 * 10_000));
    assert_eq!(
        wing_state(&after, "bomber_1").strength_bps,
        10_000 - bomber_loss
    );
    assert_eq!(
        wing_state(&after, "jagd_1").strength_bps,
        10_000 - interceptor_loss
    );
}

/// Checks that one report covers the whole mission and lists wings at their airfields.
#[test]
fn bombing_report_covers_the_whole_mission() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let (after, outcome) = execute(&world, &bomb_beach("bomber_1"));

    let domain = CombatDomain::StrategicBombing;
    let report = only_report(&outcome.combat_reports, domain, GERMAN_BEACH);
    let participant = |participant, owner, hex| RawCombatParticipant {
        participant,
        owner_nation: nation(owner),
        hex,
    };
    let wing = |id: &str| CombatParticipantRef::AirWing { id: slug(id) };
    let battery = CombatParticipantRef::FixedAttachment {
        id: slug("battery"),
    };
    assert_eq!(
        report.attacker_participants,
        [participant(wing("bomber_1"), "uk", DOVER)]
    );
    assert_eq!(report.defender_participants.len(), 2);
    for defender in [
        participant(wing("jagd_1"), "germany", KIEL),
        participant(battery, "germany", GERMAN_BEACH),
    ] {
        assert!(
            report.defender_participants.contains(&defender),
            "{defender:?}"
        );
    }
    let bomber_loss = 10_000 - u32::from(wing_state(&after, "bomber_1").strength_bps);
    assert_eq!(report.attacker_losses_bps, bomber_loss);
    assert_eq!(
        report.infra_damage_delta,
        infra_damage(&after, GERMAN_BEACH)
    );
}

/// Checks that a destroyed strike wing has no effect on its target.
#[test]
fn destroyed_strike_wing_does_no_damage() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    // Attack 30 x 10_000 on 20 x 100 reaches the limit of 8_000, more than the 100 left.
    set_wing_strength_and_experience(&mut world, "bomber_1", 100, 0);
    let (after, outcome) = execute(&world, &bomb_beach("bomber_1"));
    assert!(!after.entities().air_wings.contains_key("bomber_1"));
    assert_eq!(infra_damage(&after, GERMAN_BEACH), 0);
    let domain = CombatDomain::StrategicBombing;
    let report = only_report(&outcome.combat_reports, domain, GERMAN_BEACH);
    assert_eq!(
        (report.attacker_destroyed.len(), report.attacker_losses_bps),
        (1, 100)
    );
}

/// Checks that each sortie in a turn meets the same interceptor again.
#[test]
fn one_interceptor_fights_every_sortie() {
    let mut world = world_with_bomber();
    place_wing(&mut world, "bomber_2", "bomber", "uk", DOVER);
    place_interceptor(&mut world);
    let mut session = FowSession::new(world);
    run_in_session(&mut session, &bomb_beach("bomber_1"));
    let between = session.world().clone();
    run_in_session(&mut session, &bomb_beach("bomber_2"));

    let interceptor_strength = u128::from(wing_state(&between, "jagd_1").strength_bps);
    let second_fight = exchange(30 * interceptor_strength, 20 * 10_000);
    let loss = wing_loss(&between, AIR_COMBAT, "bomber_2", second_fight);
    assert_eq!(
        wing_state(session.world(), "bomber_2").strength_bps,
        10_000 - loss
    );
    assert_eq!(wing_state(session.world(), "jagd_1").veterancy.get(), 500);
}

/// Checks the interceptors that stay on the ground: outside their sector, or in a storm at home.
#[test]
fn distant_or_grounded_interceptors_do_not_fight() {
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    let mut distant = world_with_bomber();
    place_wing_on_mission(
        &mut distant,
        ("jagd_1", "fighter", "germany", KIEL),
        cover,
        (EMDEN, 1),
    );
    let mut grounded = world_with_bomber();
    let inland_fighter = ("jagd_1", "fighter", "germany", POSEN);
    place_wing_on_mission(&mut grounded, inland_fighter, cover, (GERMAN_BEACH, 1));
    set_weather(&mut grounded, "inland", WeatherState::SnowBlizzard);
    for (label, world) in [("distant", distant), ("grounded", grounded)] {
        let (after, _) = execute(&world, &bomb_beach("bomber_1"));
        assert_eq!(
            wing_state(&after, "bomber_1").strength_bps,
            10_000,
            "{label}"
        );
        assert_eq!(wing_state(&after, "jagd_1").strength_bps, 10_000, "{label}");
    }
}

/// Checks that a mission centred on Kiel, one hex from the beach, covers the beach with radius 1 but
/// not with radius 0.
#[test]
fn interceptor_covers_every_hex_of_its_sector() {
    let fighter = ("jagd_1", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    for (radius_hexes, fights) in [(1, true), (0, false)] {
        let mut world = world_with_bomber();
        place_wing_on_mission(&mut world, fighter, cover, (KIEL, radius_hexes));
        let (after, _) = execute(&world, &bomb_beach("bomber_1"));
        let expected = if fights {
            strength_after_interception(&world)
        } else {
            10_000
        };
        let strength = wing_state(&after, "bomber_1").strength_bps;
        assert_eq!(strength, expected, "radius {radius_hexes}");
    }
}

/// Checks that fighters outside their sector, in a storm at home or of a pre-war power do not
/// escort (INV-5), so the interceptor fights the bomber alone.
#[test]
fn distant_grounded_or_neutral_fighters_do_not_escort() {
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    for (label, owner, airfield, target) in [
        ("distant", "uk", DOVER, EMDEN),
        ("grounded", "uk", BERLIN, GERMAN_BEACH),
        ("neutral", "usa", DOVER, GERMAN_BEACH),
    ] {
        let mut world = world_with_bomber();
        place_interceptor(&mut world);
        set_owner(&mut world, BERLIN, "uk");
        set_weather(&mut world, "inland", WeatherState::SnowBlizzard);
        let fighter = ("fighter_1", "fighter", owner, airfield);
        place_wing_on_mission(&mut world, fighter, cover, (target, 1));
        let (after, _) = execute(&world, &bomb_beach("bomber_1"));
        let remaining = strength_after_interception(&world);
        let strength = |wing| wing_state(&after, wing).strength_bps;
        assert_eq!(strength("bomber_1"), remaining, "{label}");
        assert_eq!(strength("fighter_1"), 10_000, "{label}");
    }
}

/// Checks that a pre-war power's fighters do not defend an ally's land (INV-5).
#[test]
fn neutral_fighters_do_not_intercept() {
    let mut world = german_turn();
    place_wing(&mut world, "stuka_1", "bomber", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(
        &mut world,
        ("eagle_1", "fighter", "usa", DOVER),
        cover,
        (UK_BEACH, 2),
    );
    let order = air_mission("stuka_1", AirDirectiveKind::StrategicBombing, UK_BEACH, 0);
    let (after, _) = execute(&world, &order);
    assert_eq!(wing_state(&after, "stuka_1").strength_bps, 10_000);
    assert_eq!(wing_state(&after, "eagle_1").strength_bps, 10_000);
    // Yield 40, half of it as damage.
    assert_eq!(infra_damage(&after, UK_BEACH), 20);
}

/// Checks that setting air superiority fights the interceptors once and then stands.
#[test]
fn air_superiority_fights_once_and_stays_on_station() {
    let mut world = uk_turn();
    place_wing(&mut world, "fighter_1", "fighter", "uk", DOVER);
    place_interceptor(&mut world);
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let order = air_mission(
        "fighter_1",
        AirDirectiveKind::AirSuperiority,
        GERMAN_BEACH,
        1,
    );
    let (after, outcome) = execute(&world, &order);
    // Fighter against fighter only: the battery does not fire.
    let loss = wing_loss(&world, AIR_COMBAT, "fighter_1", exchange(30, 30));
    let fighter = wing_state(&after, "fighter_1");
    assert_eq!(fighter.strength_bps, 10_000 - loss);
    let directive = fighter
        .directive
        .as_ref()
        .map(|directive| directive.directive);
    assert_eq!(directive, Some(ActiveAirDirectiveKind::AirSuperiority));
    only_report(&outcome.combat_reports, CombatDomain::Air, GERMAN_BEACH);
}

/// Checks that a wing shot down while setting air superiority is a result, not an error.
#[test]
fn air_superiority_wing_can_be_destroyed_by_its_interceptors() {
    let mut world = uk_turn();
    place_wing(&mut world, "fighter_1", "fighter", "uk", DOVER);
    place_interceptor(&mut world);
    // Attack 30 x 10_000 on 30 x 100 reaches the limit of 8_000, more than the 100 left.
    set_wing_strength_and_experience(&mut world, "fighter_1", 100, 0);
    let cover = AirDirectiveKind::AirSuperiority;
    let order = air_mission("fighter_1", cover, GERMAN_BEACH, 1);
    let (after, _) = execute(&world, &order);
    assert!(!after.entities().air_wings.contains_key("fighter_1"));
}

/// Checks that interdiction spreads over the hostile land hexes of its sector only.
#[test]
fn interdiction_affects_hostile_land_in_the_sector() {
    let mut world = world_with_bomber();
    set_owner(&mut world, at(27, 4), "usa");
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 1);
    let (after, outcome) = execute(&world, &order);
    // Yield 40, divided by radius 1 + 1.
    for (land_hex, expected) in [
        (GERMAN_BEACH, 20),
        (KIEL, 20),
        (at(28, 3), 20),
        (at(28, 4), 20),
        (at(27, 4), 0),
        (EMDEN, 0),
    ] {
        assert_eq!(air_interdiction(&after, land_hex), expected, "{land_hex:?}");
    }
    assert!(outcome.combat_reports.is_empty());
}

/// Checks that interdiction uses the strength that survives interception.
#[test]
fn intercepted_interdiction_is_weaker() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 1);
    let (after, _) = execute(&world, &order);
    let remaining = strength_after_interception(&world);
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, remaining);
    // Yield 40 x remaining strength, divided by radius 1 + 1.
    let interdiction = 40 * u32::from(remaining) / 10_000 / 2;
    assert_eq!(
        u32::from(air_interdiction(&after, GERMAN_BEACH)),
        interdiction
    );
}

/// Checks that batteries on the target hex fire at an interdiction sortie before it acts.
#[test]
fn anti_aircraft_fire_weakens_interdiction() {
    let mut world = world_with_bomber();
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 0);
    let (after, outcome) = execute(&world, &order);
    // Battery 10 on the bomber's defense 20.
    let remaining = 10_000 - wing_loss(&world, AIR_DEFENSE_FIRE, "bomber_1", exchange(10, 20));
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, remaining);
    // Yield 40 x remaining strength, divided by radius 0 + 1.
    let interdiction = 40 * u32::from(remaining) / 10_000;
    assert_eq!(
        u32::from(air_interdiction(&after, GERMAN_BEACH)),
        interdiction
    );
    only_report(&outcome.combat_reports, CombatDomain::Air, GERMAN_BEACH);
}

/// Checks that a refitted bomber acts with the stats of its own tier.
#[test]
fn refitted_bomber_has_a_stronger_effect() {
    let mut world = world_with_bomber();
    refit_wing(&mut world, "bomber_1");
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 0);
    let (after, _) = execute(&world, &order);
    // The tier raises ground attack from 40 to 40 x 1.5 = 60.
    assert_eq!(air_interdiction(&after, GERMAN_BEACH), 60);
}

/// Checks that repeated effects stop at `100` and never lower a higher value (INV-7).
#[test]
fn capped_effects_never_exceed_or_lower_the_limit() {
    let mut world = world_with_bomber();
    for wing in ["bomber_2", "bomber_3"] {
        place_wing(&mut world, wing, "bomber", "uk", DOVER);
    }
    for (land_hex, value) in [(GERMAN_BEACH, 95), (KIEL, 130)] {
        world
            .set_hex_air_interdiction(hex(land_hex), value)
            .expect("set interdiction");
        world
            .set_hex_infra_damage(hex(land_hex), value)
            .expect("set damage");
    }
    let mut session = FowSession::new(world);
    let interdiction = AirDirectiveKind::Interdiction;
    run_in_session(
        &mut session,
        &air_mission("bomber_1", interdiction, GERMAN_BEACH, 1),
    );
    let bombing = run_in_session(&mut session, &bomb_beach("bomber_2"));
    let bomb_kiel = air_mission("bomber_3", AirDirectiveKind::StrategicBombing, KIEL, 0);
    run_in_session(&mut session, &bomb_kiel);
    let after = session.world();
    assert_eq!(
        (
            air_interdiction(after, GERMAN_BEACH),
            air_interdiction(after, KIEL)
        ),
        (100, 130)
    );
    assert_eq!(
        (infra_damage(after, GERMAN_BEACH), infra_damage(after, KIEL)),
        (100, 130)
    );
    assert_eq!(bombing.combat_reports[0].infra_damage_delta, 5);
}

/// Checks that strength and the worse weather of airfield and target scale the effect.
#[test]
fn strength_and_mud_reduce_the_effect() {
    let mut world = world_with_bomber();
    set_wing_strength_and_experience(&mut world, "bomber_1", 5_000, 0);
    set_weather(&mut world, "west", WeatherState::MudRain);
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 0);
    let (after, _) = execute(&world, &order);
    // 40 x 0.5 x 0.6 = 12.
    assert_eq!(air_interdiction(&after, GERMAN_BEACH), 12);
}

/// Checks that mud at both airfield and target counts once.
#[test]
fn mud_at_both_hexes_reduces_the_effect_once() {
    let mut world = world_with_bomber();
    for zone in ["west", "east"] {
        set_weather(&mut world, zone, WeatherState::MudRain);
    }
    let order = air_mission("bomber_1", AirDirectiveKind::Interdiction, GERMAN_BEACH, 0);
    let (after, _) = execute(&world, &order);
    // 40 x 0.6 = 24.
    assert_eq!(air_interdiction(&after, GERMAN_BEACH), 24);
}

/// Checks that mud weakens neither side of an interception.
#[test]
fn mud_does_not_affect_interception() {
    let mut world = world_with_bomber();
    place_interceptor(&mut world);
    for zone in ["west", "east"] {
        set_weather(&mut world, zone, WeatherState::MudRain);
    }
    let (after, _) = execute(&world, &bomb_beach("bomber_1"));
    let strength = |wing| wing_state(&after, wing).strength_bps;
    assert_eq!(strength("bomber_1"), strength_after_interception(&world));
    // Bomber air attack 10 on the interceptor's defense 30.
    let interceptor_loss = wing_loss(&world, AIR_COMBAT, "jagd_1", exchange(10, 30));
    assert_eq!(strength("jagd_1"), 10_000 - interceptor_loss);
}

/// Checks that a patrol reveals its whole sector.
#[test]
fn patrol_reveals_its_sector() {
    let (after, outcome) = execute(&world_with_bomber(), &patrol_sea());
    assert_eq!(revealed_hexes(&after, "allies"), patrol_sector());
    assert!(outcome.combat_reports.is_empty());
}

/// Checks that a patrol takes the fleet's anti-aircraft fire and then strikes all its ships.
#[test]
fn patrol_strikes_the_fleet_in_its_target_hex() {
    let mut world = world_with_bomber();
    let ships = [("bismarck", "battleship"), ("u_1", "submarine")];
    place_task_force(&mut world, "high_seas_fleet", "germany", at(20, 2), &ships);
    set_weather(&mut world, "east", WeatherState::MudRain);
    let (after, outcome) = execute(&world, &patrol_sea());

    // Anti-air 20 + 0 on defense 20.
    let fire_loss = wing_loss(&world, AIR_DEFENSE_FIRE, "bomber_1", exchange(20, 20));
    let remaining = 10_000 - fire_loss;
    let bomber = wing_state(&after, "bomber_1");
    assert_eq!(
        (bomber.strength_bps, bomber.veterancy.get()),
        (remaining, 250)
    );
    // Naval attack 40 at the remaining strength and 0.6 for mud, on 100 + 10 = 110.
    let strike = exchange(40 * u128::from(remaining) * 6_000, 110 * 10_000 * 10_000);
    for ship in ["bismarck", "u_1"] {
        let loss = ship_loss(&world, ANTI_SHIP_STRIKE, ship, strike);
        let struck_ship = ship_at_sea(&after, "high_seas_fleet", ship);
        assert_eq!(struck_ship.hp_bps, 10_000 - loss, "{ship}");
        assert_eq!(struck_ship.veterancy.get(), 250, "{ship}");
    }
    only_report(&outcome.combat_reports, CombatDomain::Air, at(20, 2));
}

/// Checks that a patrol shot down by interceptors sees nothing.
#[test]
fn patrol_destroyed_by_interceptors_reveals_nothing() {
    let mut world = world_with_bomber();
    let fighter = ("jagd_1", "fighter", "germany", KIEL);
    let cover = ActiveAirDirectiveKind::AirSuperiority;
    place_wing_on_mission(&mut world, fighter, cover, (at(20, 2), 1));
    set_wing_strength_and_experience(&mut world, "bomber_1", 100, 0);
    let (after, _) = execute(&world, &patrol_sea());
    assert!(!after.entities().air_wings.contains_key("bomber_1"));
    assert_eq!(revealed_hexes(&after, "allies"), []);
}

/// Checks that a patrol shot down by the fleet it attacks has already revealed its sector.
#[test]
fn patrol_destroyed_by_ship_fire_still_reveals_its_sector() {
    let mut world = world_with_bomber();
    place_german_destroyer(&mut world, at(20, 2));
    set_wing_strength_and_experience(&mut world, "bomber_1", 100, 0);
    let (after, _) = execute(&world, &patrol_sea());
    assert!(!after.entities().air_wings.contains_key("bomber_1"));
    assert_eq!(revealed_hexes(&after, "allies"), patrol_sector());
    assert_eq!(ship_at_sea(&after, "hunters", "z_1").hp_bps, 10_000);
}

/// Checks that a patrol only looks at a neutral fleet (INV-5).
#[test]
fn patrol_does_not_strike_a_neutral_fleet() {
    let mut world = world_with_bomber();
    place_neutral_destroyer(&mut world, at(20, 2));
    let (after, outcome) = execute(&world, &patrol_sea());
    assert_eq!(ship_at_sea(&after, "americans", "reuben").hp_bps, 10_000);
    assert_eq!(wing_state(&after, "bomber_1").strength_bps, 10_000);
    assert!(outcome.combat_reports.is_empty());
}
