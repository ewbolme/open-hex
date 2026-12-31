//! Embarking, landing and assaulting (design section 2.6; G-4, INV-4, INV-5).

mod common;

use common::actions::{assault, disembark, embark};
use common::forces::{
    fuel, leave_stale_support, place_battery, place_embarked_unit, place_landing_force,
    place_mixed_batteries, place_task_force, place_unit, place_wing_on_mission, readiness,
    revealed_hexes, set_fuel, unit_state, wing_state,
};
use common::scenario::{
    DOVER, GERMAN_BEACH, ISLAND, UK_BEACH, at, german_turn, hex, nation, slug, uk_turn,
};
use common::session::{execute, run_in_session};
use fog_of_war::{CombatDomain, FowSession};
use ground_and_supply::{GroundActionOutcome, GroundCombatRequest, resolve_ground_combat};
use naval_and_air_ops::NavalAirOutcome;
use sim_core::{
    ActiveAirDirectiveKind, CombatSupportInput, DomainEvent, GroundUnitLocation, HexCoord,
    PlayableSide, SimPhaseId, VeterancyXp, WorldState,
};

/// Starts the UK turn with `marines` aboard `landing_force` off the German beach.
fn world_with_landing_force(ships: &[(&str, &str)]) -> WorldState {
    let mut world = uk_turn();
    place_landing_force(&mut world, at(26, 3), ships);
    world
}

/// Places a fully supplied German division on the beach with an entrenchment level.
fn place_garrison(world: &mut WorldState, entrenchment: u8) {
    place_unit(world, "garrison", "germany", GERMAN_BEACH);
    world
        .entrench_ground_unit(&slug("garrison"), entrenchment, false)
        .expect("entrench the garrison");
    world
        .set_hex_supply_level(hex(GERMAN_BEACH), 100)
        .expect("supply the garrison");
}

/// Fights the landing with `ground_and_supply` directly, using the modifiers the design states.
fn fight_reference_combat(
    world: &WorldState,
    extra_defender_bps: i32,
) -> (WorldState, GroundActionOutcome) {
    let mut reference = world.clone();
    let request = GroundCombatRequest {
        domain: CombatDomain::Amphibious,
        phase_id: SimPhaseId(450),
        attacker_id: slug("marines"),
        attacker_hex: hex(at(26, 3)),
        defender_id: slug("garrison"),
        target_hex: hex(GERMAN_BEACH),
        allow_combat_support: true,
        allow_retreat: true,
        allow_advance_and_capture: true,
        extra_attacker_bps: -3_000,
        extra_defender_bps,
    };
    let outcome = resolve_ground_combat(&mut reference, &request).expect("reference combat");
    (reference, outcome)
}

/// Returns where a unit is.
fn location(world: &WorldState, unit: &str) -> GroundUnitLocation {
    unit_state(world, unit).location.clone()
}

/// Returns the location of a unit aboard the landing force.
fn aboard() -> GroundUnitLocation {
    GroundUnitLocation::Embarked {
        task_force_id: slug("landing_force"),
    }
}

/// Checks that a unit is ashore at `land_hex` and spent.
fn assert_landed(world: &WorldState, unit: &str, land_hex: HexCoord) {
    let landed = unit_state(world, unit);
    let ashore = GroundUnitLocation::LandHex { hex: hex(land_hex) };
    assert_eq!(landed.location, ashore, "{unit}");
    let readiness = (landed.movement_points_remaining, landed.has_acted);
    assert_eq!(readiness, (0, true), "{unit}");
}

/// Checks that embarking spends the unit and removes its entrenchment.
#[test]
fn embarked_unit_is_spent_and_loses_its_entrenchment() {
    let mut world = uk_turn();
    place_task_force(
        &mut world,
        "landing_force",
        "uk",
        at(3, 2),
        &[("lst", "transport")],
    );
    place_unit(&mut world, "marines", "uk", UK_BEACH);
    world
        .entrench_ground_unit(&slug("marines"), 3, false)
        .expect("entrench the marines");
    let (after, _) = execute(&world, &embark("marines", "landing_force"));

    let marines = unit_state(&after, "marines");
    assert_eq!(marines.location, aboard());
    assert_eq!(marines.entrenchment, 0);
    assert_eq!(
        (marines.movement_points_remaining, marines.has_acted),
        (0, true)
    );
    assert_eq!(readiness(&after, "landing_force"), (0, false));
}

/// Checks that one Task Force can land two units in a turn, each of which is then spent.
#[test]
fn one_task_force_lands_two_units_in_a_turn() {
    let mut world = uk_turn();
    place_landing_force(&mut world, at(3, 2), &[("lst", "transport")]);
    place_embarked_unit(&mut world, "guards", "uk", "landing_force");
    let mut session = FowSession::new(world);
    run_in_session(
        &mut session,
        &disembark("marines", "landing_force", UK_BEACH),
    );
    run_in_session(&mut session, &disembark("guards", "landing_force", DOVER));

    let after = session.world();
    assert_eq!(readiness(after, "landing_force"), (0, false));
    for (unit, landing_hex) in [("marines", UK_BEACH), ("guards", DOVER)] {
        assert_landed(after, unit, landing_hex);
    }
}

/// Checks that a strong garrison repulses the landing with the stated modifiers and that the
/// marines stay aboard.
#[test]
fn repulsed_assault_leaves_the_unit_aboard() {
    let mut world = world_with_landing_force(&[("lst", "transport")]);
    place_garrison(&mut world, 5);
    // A battery of 60 would give 6_000 and is limited to 4_000.
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (0, 60));
    let (reference, combat) = fight_reference_combat(&world, 4_000);
    assert_eq!(
        location(&reference, "marines"),
        aboard(),
        "fixture repulses the landing"
    );

    let (after, outcome) = execute(&world, &assault("marines", "landing_force", GERMAN_BEACH));
    assert_eq!(
        unit_state(&after, "marines"),
        unit_state(&reference, "marines")
    );
    assert_eq!(
        unit_state(&after, "garrison"),
        unit_state(&reference, "garrison")
    );
    assert_eq!(outcome.combat_reports, combat.combat_reports);
    assert_eq!(readiness(&after, "landing_force"), (0, false));
    assert_eq!(fuel(&after, "uk"), 98);
}

/// Checks that only the coastal batteries on the target hex that are friendly to its owner add to
/// the defense: 12 + 8 give 2_000.
#[test]
fn only_the_target_owners_batteries_on_the_hex_defend() {
    let mut world = world_with_landing_force(&[("lst", "transport")]);
    place_garrison(&mut world, 5);
    place_mixed_batteries(&mut world);
    let (_, combat) = fight_reference_combat(&world, 2_000);
    let (_, outcome) = execute(&world, &assault("marines", "landing_force", GERMAN_BEACH));
    assert_eq!(outcome.combat_reports, combat.combat_reports);
}

/// Checks that a landing against a weak garrison takes the beach.
#[test]
fn successful_assault_captures_the_beach() {
    let mut world = world_with_landing_force(&[("lst", "transport")]);
    place_garrison(&mut world, 0);
    world
        .set_ground_unit_strength_and_xp(&slug("garrison"), 500, VeterancyXp::ZERO, None, None)
        .expect("weaken the garrison");
    let (reference, combat) = fight_reference_combat(&world, 0);

    let (after, outcome) = execute(&world, &assault("marines", "landing_force", GERMAN_BEACH));
    let ashore = GroundUnitLocation::LandHex {
        hex: hex(GERMAN_BEACH),
    };
    assert_eq!(location(&after, "marines"), ashore);
    assert_eq!(
        unit_state(&after, "marines"),
        unit_state(&reference, "marines")
    );
    assert_eq!(outcome.events, combat.events);
    assert_eq!(outcome.combat_reports, combat.combat_reports);
}

/// Checks that an assault uses close air support and bombardment and clears both afterwards.
#[test]
fn assault_applies_and_clears_its_own_support() {
    let mut world = world_with_landing_force(&[("lst", "transport"), ("warspite", "battleship")]);
    place_garrison(&mut world, 5);
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(&mut world, bomber, mission, (GERMAN_BEACH, 0));

    let mut supported_world = world.clone();
    supported_world
        .set_combat_support(CombatSupportInput {
            target_hex: hex(GERMAN_BEACH),
            attacker_side: PlayableSide::Allies,
            // Yield 40 x 100 per point, and half of it as penalty.
            cas_attack_bonus_bps: 4_000,
            cas_defense_penalty_bps: 2_000,
            // Surface attack 60 x 50 per point, and half of it as penalty.
            shore_bombardment_attack_bonus_bps: 3_000,
            shore_bombardment_defense_penalty_bps: 1_500,
            supporting_air_wings: [slug("bomber_1")].into(),
            supporting_task_forces: [slug("landing_force")].into(),
        })
        .expect("reference support");
    let (_, combat) = fight_reference_combat(&supported_world, 0);

    let (after, outcome) = execute(&world, &assault("marines", "landing_force", GERMAN_BEACH));
    assert_eq!(outcome.combat_reports, combat.combat_reports);
    assert_eq!(after.turn_meta().combat_support, None);
}

/// Checks that hostile and unowned hexes without defenders are taken without combat.
#[test]
fn undefended_coast_is_captured_without_combat() {
    for (label, position, target, old_owner) in [
        ("hostile", at(26, 3), GERMAN_BEACH, Some(nation("germany"))),
        ("unowned", at(8, 2), ISLAND, None),
    ] {
        let mut world = uk_turn();
        place_landing_force(&mut world, position, &[("lst", "transport")]);
        let (after, outcome) = execute(&world, &assault("marines", "landing_force", target));

        assert_landed(&after, "marines", target);
        let owner_slot = after.hex_dynamic(hex(target)).expect("in bounds").owner;
        let owner = owner_slot.map(|slot| after.nation_for_slot(slot).expect("known owner"));
        assert_eq!(owner, Some(&nation("uk")), "{label}");
        let captured = DomainEvent::HexCaptured {
            hex: target,
            old_owner,
            new_owner: nation("uk"),
            has_port: false,
            has_airfield: false,
        };
        let events: Vec<_> = outcome.events.iter().map(|entry| &entry.event).collect();
        assert_eq!(events, [&captured], "{label}");
        assert!(outcome.combat_reports.is_empty(), "{label}");
        assert_eq!(fuel(&after, "uk"), 98, "{label}");
        assert_eq!(readiness(&after, "landing_force"), (0, false), "{label}");
    }
}

/// Checks that a landing without a defender flies no support, although a wing covers the beach
/// and guns there would hit it.
#[test]
fn undefended_landing_uses_no_support() {
    let mut world = world_with_landing_force(&[("lst", "transport"), ("warspite", "battleship")]);
    let bomber = ("bomber_1", "bomber", "uk", DOVER);
    let mission = ActiveAirDirectiveKind::CloseAirSupport;
    place_wing_on_mission(&mut world, bomber, mission, (GERMAN_BEACH, 0));
    place_battery(&mut world, "battery", "germany", GERMAN_BEACH, (10, 0));
    leave_stale_support(&mut world);
    let (after, outcome) = execute(&world, &assault("marines", "landing_force", GERMAN_BEACH));
    assert_eq!(
        wing_state(&after, "bomber_1"),
        wing_state(&world, "bomber_1")
    );
    assert!(outcome.combat_reports.is_empty());
    assert_eq!(after.turn_meta().combat_support, None);
}

/// Checks that an unseen neutral unit stops the landing without combat (INV-2, INV-5).
#[test]
fn unseen_neutral_unit_stops_the_landing() {
    let mut world = german_turn();
    place_task_force(
        &mut world,
        "landing_force",
        "germany",
        at(8, 2),
        &[("lst", "transport")],
    );
    place_unit(&mut world, "americans", "usa", ISLAND);
    place_embarked_unit(&mut world, "marines", "germany", "landing_force");
    set_fuel(&mut world, "germany", 10);
    let (after, outcome) = execute(&world, &assault("marines", "landing_force", ISLAND));

    let marines = unit_state(&after, "marines");
    assert_eq!(marines.location, aboard());
    assert_eq!(
        (marines.movement_points_remaining, marines.has_acted),
        (0, true)
    );
    assert_eq!(
        unit_state(&after, "americans"),
        unit_state(&world, "americans")
    );
    assert_eq!(revealed_hexes(&after, "axis"), [hex(ISLAND)]);
    assert_eq!(fuel(&after, "germany"), 8);
    assert_eq!(
        after.hex_dynamic(hex(ISLAND)).expect("in bounds").owner,
        None
    );
    assert_eq!(outcome, NavalAirOutcome::default());
}
