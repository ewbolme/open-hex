//! Figures of a power turn that depend on where forces stand (design §1.4, §2.3.1): war, capital,
//! land contact, idle units in the rear and industrial capacity.

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::GameOptions;
use common::catalog::INFANTRY;
use common::games::{play_british_turn, play_script, power_round, stop_after};
use common::orders::{
    disembark, embark, entrench, land_by_force, march, order_infantry, reassign, refit, reinforce,
    research,
};
use common::scenario::{
    BERLIN, GERMANY, LONDON, MATCH_SEED, OSTEND, UK, add_belgium, add_convoy, add_event,
    add_ground_unit, add_third_power, at, border_bundle, flood_columns, hex_mut, major, power_mut,
    slug, theater,
};
use fog_of_war::SimulationEngine;
use scenario_schema::CommandNodeDef;
use sim_core::{
    CommandNodeKind, EventEffect, HexCoord, ScenarioBundle, TechTierModifiers, TechTrackDef,
};
use turn_engine::TurnEngine;

/// A power is at war only when there is a nation it may attack, whatever its own flag says.
#[test]
fn power_is_at_war_only_with_a_nation_it_may_attack() {
    for germany_at_war in [true, false] {
        let mut bundle = border_bundle();
        power_mut(&mut bundle, GERMANY).initial_belligerent = germany_at_war;
        let record = play_british_turn(bundle, Vec::new());
        for power in [UK, GERMANY] {
            assert_eq!(power_round(&record, 1, power).at_war, germany_at_war);
        }
    }
}

/// A power loses `holds_capital` while the other side controls its capital, and has it again once
/// it has retaken the capital.
#[test]
fn capital_counts_as_lost_while_the_enemy_controls_it() {
    let mut bundle = border_bundle();
    hex_mut(&mut bundle, at(1, 0)).initial_owner = Some(major(GERMANY));
    add_ground_unit(&mut bundle, "german", GERMANY, at(1, 0), 10_000);
    add_ground_unit(&mut bundle, "uk_guard", UK, at(4, 3), 10_000);
    let turns = vec![
        (1, GERMANY, vec![march("german", &[LONDON])]),
        (2, GERMANY, vec![march("german", &[at(1, 0), at(2, 0)])]),
        (3, UK, vec![march("uk_guard", &[at(3, 2), at(2, 2)])]),
        (
            4,
            UK,
            vec![march("uk_guard", &[at(1, 1), at(0, 1), LONDON])],
        ),
    ];
    let record = play_script(bundle, turns, &stop_after(4));
    let held: Vec<_> = (1..=4)
        .map(|round| power_round(&record, round, UK).holds_capital)
        .collect();
    assert_eq!(held, [true, false, false, true]);
    assert!(power_round(&record, 2, GERMANY).holds_capital);
}

/// A capital that another power of the same side controls is still held.
#[test]
fn capital_held_by_an_ally_counts_as_held() {
    let mut bundle = border_bundle();
    add_third_power(&mut bundle, "italy", at(15, 3));
    let handover = EventEffect::TransferHexes {
        hexes: vec![BERLIN],
        new_owner: major("italy"),
    };
    add_event(&mut bundle, "handover", 2, vec![handover]);
    let record = play_script(bundle, Vec::new(), &stop_after(2));
    assert!(power_round(&record, 2, GERMANY).holds_capital);
}

/// Builds the border war with one British unit at `unit_hex`.
fn lone_british_unit(unit_hex: HexCoord) -> ScenarioBundle {
    let mut bundle = border_bundle();
    add_ground_unit(&mut bundle, "uk_unit", UK, unit_hex, 10_000);
    bundle
}

/// Builds [`lone_british_unit`] at a sea that separates all British hexes from the German ones.
fn separated_by_sea() -> ScenarioBundle {
    let mut bundle = lone_british_unit(at(8, 1));
    flood_columns(&mut bundle, &[9]);
    bundle
}

/// Land contact needs a war, a hostile hex within reach and land all the way to it.
#[test]
fn land_contact_needs_war_reach_and_a_way_over_land() {
    let mut at_peace = lone_british_unit(OSTEND);
    power_mut(&mut at_peace, GERMANY).initial_belligerent = false;
    let mut beside_a_neutral = lone_british_unit(at(5, 2));
    add_belgium(&mut beside_a_neutral);
    let cases = [
        ("a neighbouring hex", lone_british_unit(OSTEND), 1, true),
        (
            "two steps with reach 2",
            lone_british_unit(at(8, 1)),
            2,
            true,
        ),
        (
            "two steps with reach 1",
            lone_british_unit(at(8, 1)),
            1,
            false,
        ),
        ("peace", at_peace, 6, false),
        ("a neutral neighbour", beside_a_neutral, 1, false),
        ("a sea between", separated_by_sea(), 15, false),
        ("no ground unit", border_bundle(), 15, false),
    ];
    for (case, bundle, land_contact_reach, expected) in cases {
        let options = GameOptions {
            land_contact_reach,
            ..stop_after(1)
        };
        let record = play_script(bundle, Vec::new(), &options);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.land_contact, expected, "{case}");
    }
}

/// Builds [`lone_british_unit`] far from the front with a unit that has lost strength.
fn damaged_british_unit() -> ScenarioBundle {
    let mut bundle = lone_british_unit(at(2, 1));
    let unit = bundle.oob.ground_units.get_mut("uk_unit");
    unit.expect("fixture: the unit was added").strength_bps = 9_000;
    bundle
}

/// Builds [`lone_british_unit`] on the coast beside the task force `convoy`.
fn beside_a_convoy() -> ScenarioBundle {
    let mut bundle = lone_british_unit(at(2, 1));
    flood_columns(&mut bundle, &[3]);
    add_convoy(&mut bundle, at(3, 1));
    bundle
}

/// A ground unit is idle in the rear only without an order, off every victory hex and more than
/// eight hexes from the enemy; digging in is no order.
#[test]
fn rear_idle_units_are_those_left_without_a_use() {
    let with_german_at = |unit_hex: HexCoord, german_hex: HexCoord| {
        let mut bundle = lone_british_unit(unit_hex);
        add_ground_unit(&mut bundle, "german", GERMANY, german_hex, 10_000);
        bundle
    };
    let step_aside = march("uk_unit", &[at(2, 2)]);
    let cases = [
        ("left alone", lone_british_unit(at(2, 1)), vec![], 1),
        (
            "dug in",
            lone_british_unit(at(2, 1)),
            vec![entrench("uk_unit")],
            1,
        ),
        ("marched", lone_british_unit(at(2, 1)), vec![step_aside], 0),
        ("on a victory hex", lone_british_unit(LONDON), vec![], 0),
        (
            "an enemy eight hexes away",
            with_german_at(at(2, 1), at(10, 1)),
            vec![],
            0,
        ),
        (
            "an enemy nine hexes away",
            with_german_at(at(2, 1), at(11, 1)),
            vec![],
            1,
        ),
        (
            "reinforced",
            damaged_british_unit(),
            vec![reinforce("uk_unit")],
            0,
        ),
        ("embarked", beside_a_convoy(), vec![embark("uk_unit")], 0),
    ];
    for (case, bundle, steps, expected) in cases {
        let record = play_british_turn(bundle, steps);
        let turn = power_round(&record, 1, UK);
        assert_eq!(turn.rear_idle_ground_units, expected, "{case}");
    }
}

/// A unit that is carried at sea is never idle, but it still counts among the ground units.
#[test]
fn unit_at_sea_is_counted_but_never_idle() {
    let turns = vec![(1, UK, vec![embark("uk_unit")])];
    let record = play_script(beside_a_convoy(), turns, &stop_after(2));
    let turn = power_round(&record, 2, UK);
    assert_eq!(turn.ground_units, 1);
    assert_eq!(turn.rear_idle_ground_units, 0);
}

/// Returns the capacity that the engine gives Britain for its first turn.
fn british_capacity(bundle: ScenarioBundle) -> i64 {
    let engine = TurnEngine::from_scenario(bundle, MATCH_SEED).expect("fixture: the game starts");
    assert_eq!(engine.active_power().as_str(), UK, "fixture");
    let world = engine.world().expect("fixture: a sound engine");
    world.economy().stockpiles[UK].available_ic
}

/// A power that orders nothing leaves its whole capacity unspent.
#[test]
fn idle_industry_leaves_the_whole_capacity_unspent() {
    let capacity = british_capacity(border_bundle());
    assert!(capacity > 0, "fixture: Britain has an industry");
    let record = play_british_turn(border_bundle(), Vec::new());
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.capacity_available, Some(capacity));
    assert_eq!(turn.capacity_unspent, Some(capacity));
}

/// A power that queues production for its whole capacity shows none of it as unspent, although the
/// engine pays the queue only when the turn ends.
#[test]
fn queued_production_is_not_unspent_capacity() {
    let capacity = british_capacity(border_bundle());
    let items = capacity / 50 + 1;
    let orders = (0..items)
        .map(|_| order_infantry(UK, at(2, 1)))
        .collect::<Vec<_>>();
    let record = play_british_turn(border_bundle(), orders);
    let turn = power_round(&record, 1, UK);
    assert_eq!(turn.capacity_available, Some(capacity));
    assert_eq!(turn.capacity_unspent, Some(0));
}

/// Builds [`lone_british_unit`] far from the front with a field headquarters, `uk_field_hq`.
fn beside_a_field_headquarters() -> ScenarioBundle {
    let mut bundle = lone_british_unit(at(2, 1));
    let headquarters = CommandNodeDef {
        major_power_id: slug(UK),
        parent: Some(slug(&theater(UK))),
        kind: CommandNodeKind::FieldHq { hex: at(1, 1) },
    };
    let command_nodes = &mut bundle.oob.command_nodes;
    command_nodes.insert(slug("uk_field_hq"), headquarters);
    bundle
}

/// Builds [`lone_british_unit`] far from the front with the technology `weapons` for its type.
fn with_a_weapon_to_research() -> ScenarioBundle {
    let mut bundle = lone_british_unit(at(2, 1));
    let weapons = TechTrackDef {
        max_tier: 1,
        tier_costs_ic: vec![1],
        tier_modifiers: vec![TechTierModifiers {
            attack_bonus_bps: 0,
            defense_bonus_bps: 0,
            movement_bonus: 0,
            range_bonus: 0,
            sensor_bonus: 0,
            ic_efficiency_bps: 0,
        }],
    };
    bundle.tech.tracks.insert(slug("weapons"), weapons);
    let infantry = bundle.unit_types.ground.get_mut(INFANTRY);
    infantry.expect("fixture: the unit type exists").tech_track = Some(slug("weapons"));
    bundle
}

/// A unit that an order put to use in the second round is not idle there, although it ends the turn
/// on land and far from the enemy. Without an order it would be.
#[test]
fn unit_used_by_any_order_is_not_idle() {
    let mut beside_a_hostile_coast = beside_a_convoy();
    hex_mut(&mut beside_a_hostile_coast, at(4, 1)).initial_owner = Some(major(GERMANY));
    let embarked_first = vec![embark("uk_unit")];
    let cases = [
        (
            "reassigned",
            beside_a_field_headquarters(),
            vec![],
            reassign("uk_unit", "uk_field_hq"),
        ),
        (
            "refitted",
            with_a_weapon_to_research(),
            vec![research("weapons", 1)],
            refit("uk_unit"),
        ),
        (
            "disembarked",
            beside_a_convoy(),
            embarked_first.clone(),
            disembark("uk_unit", at(2, 1)),
        ),
        (
            "landed by force",
            beside_a_hostile_coast,
            embarked_first,
            land_by_force("uk_unit", at(4, 1)),
        ),
    ];
    for (case, bundle, first_steps, order) in cases {
        let turns = vec![(1, UK, first_steps), (2, UK, vec![order])];
        let record = play_script(bundle, turns, &stop_after(3));
        let idle_units = |round| power_round(&record, round, UK).rear_idle_ground_units;
        assert_eq!((idle_units(2), idle_units(3)), (0, 1), "{case}");
    }
}
