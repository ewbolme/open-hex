//! Theatre directives of `plan_theater_directives`: order, posture, priority, main effort,
//! national focus and derived roles (design §2.2.2 and §2.3.2, invariants INV-3 and INV-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use std::collections::BTreeSet;

use common::catalog::INFANTRY;
use common::planning::{directives, directives_for, planner_input};
use common::scenario::{
    UK_MAIN, add_ground_unit, add_theater, at, duel, front_bundle, give_hexes, hex_mut, make_sea,
    set_peace, slug, start,
};
use sim_core::{RoleArchetype, RoleBindingDef, RoleTopology, ScenarioBundle, hex_distance};
use standard_ai::{PlannerInput, TheaterDirectivePlan, plan_theater};
use tactical_executor::OperationalPosture;
use turn_engine::TurnEngine;

/// Names the theatres that the plan marks as the main effort.
fn main_efforts(plan: &TheaterDirectivePlan) -> Vec<&str> {
    plan.theater_directives
        .iter()
        .filter(|directive| directive.main_effort)
        .map(|directive| directive.theater_command_id.as_str())
        .collect()
}

/// The posture follows the table of §2.3.2. Both sides use the same unit type, so the strength
/// ratio is the ratio of the strengths, and each case lies far from the limits of its row, which
/// `posture_boundaries.rs` covers.
#[test]
fn posture_follows_the_situation_of_the_theatre() {
    use OperationalPosture::{Balanced, Defensive, Hold, Offensive};
    let near = at(12, 0);
    let far = at(1, 1);
    let cases = [
        ("no enemy unit in sight", near, 10_000, None, Offensive),
        ("twice as strong", near, 10_000, Some(5_000), Offensive),
        ("equally strong", near, 10_000, Some(10_000), Balanced),
        ("half as strong", near, 5_000, Some(10_000), Defensive),
        ("no hostile hex in reach", far, 10_000, None, Balanced),
    ];
    for (case, unit_hex, british_bps, german_bps, expected) in cases {
        let plan = directives(&start(duel(unit_hex, british_bps, german_bps)));
        assert_eq!(plan.theater_directives[0].posture, expected, "{case}");
    }

    let mut peace = duel(near, 10_000, None);
    set_peace(&mut peace);
    let plan = directives(&start(peace));
    assert_eq!(plan.theater_directives[0].posture, Hold, "not at war");
}

/// Builds four British theatres in different situations: `uk_a` near Berlin at `(23, 0)`, `uk_b`
/// near a plain German hex at `(23, 11)`, `uk_c` far from both and `uk_d` alone on an island.
/// `uk_main` is taken out.
fn four_theaters() -> ScenarioBundle {
    let mut bundle = front_bundle(24, 12);
    give_hexes(&mut bundle, "germany", vec![at(23, 11)]);
    make_sea(&mut bundle, "strait", vec![at(0, 10), at(1, 10), at(1, 11)]);
    bundle.oob.command_nodes.remove(UK_MAIN);
    let british_roles = bundle.roles.power_roles.get_mut("uk").expect("roles");
    british_roles.retain(|_, binding| binding.command_node_id.as_str() != UK_MAIN);
    for (theater, unit_hex) in [
        ("uk_a", at(20, 0)),
        ("uk_b", at(20, 11)),
        ("uk_c", at(8, 5)),
        ("uk_d", at(0, 11)),
    ] {
        add_theater(&mut bundle, "uk", theater);
        let unit = format!("{theater}_unit");
        add_ground_unit(&mut bundle, &unit, INFANTRY, theater, unit_hex);
    }
    bundle
}

/// Every theatre of the power gets one directive, with its bound commander, in node order.
#[test]
fn each_theatre_gets_one_directive_in_command_node_order() {
    let plan = directives(&start(four_theaters()));

    let theaters: Vec<(&str, &str)> = plan
        .theater_directives
        .iter()
        .map(|directive| {
            (
                directive.theater_command_id.as_str(),
                directive.role_id.as_str(),
            )
        })
        .collect();
    assert_eq!(
        theaters,
        [
            ("uk_a", "uk_a_commander"),
            ("uk_b", "uk_b_commander"),
            ("uk_c", "uk_c_commander"),
            ("uk_d", "uk_d_commander"),
        ]
    );
}

/// The first matching rule gives the priority: main effort 1, hostile hex in reach 2, advance 3,
/// hold at war 4, and 5 for every theatre at peace.
#[test]
fn priority_follows_the_first_matching_rule() {
    let mut peace = four_theaters();
    set_peace(&mut peace);
    for (case, bundle, expected) in [
        ("war", four_theaters(), [1, 2, 3, 4]),
        ("peace", peace, [5, 5, 5, 5]),
    ] {
        let priorities: Vec<u8> = directives(&start(bundle))
            .theater_directives
            .iter()
            .map(|directive| directive.priority)
            .collect();
        assert_eq!(priorities, expected, "{case}");
    }
}

/// The theatre that can take Berlin is the main effort and Berlin is the national focus.
#[test]
fn the_best_capture_target_makes_the_main_effort_and_the_focus() {
    let plan = directives(&start(four_theaters()));

    assert_eq!(main_efforts(&plan), ["uk_a"]);
    assert_eq!(plan.national_focus, Some(at(23, 0)));
}

/// A power with no capture target has neither: the enemy is out of reach or there is peace.
#[test]
fn without_a_capture_target_there_is_no_main_effort_and_no_focus() {
    let mut peace = duel(at(12, 0), 10_000, None);
    set_peace(&mut peace);
    for (case, bundle) in [
        ("out of reach", duel(at(1, 1), 10_000, None)),
        ("peace", peace),
    ] {
        let plan = directives(&start(bundle));
        assert_eq!(main_efforts(&plan), Vec::<&str>::new(), "{case}");
        assert_eq!(plan.national_focus, None, "{case}");
    }
}

/// A hostile hex that is near but lies across water is not in reach.
#[test]
fn a_hostile_hex_across_water_is_not_in_reach() {
    let mut bundle = duel(at(12, 0), 10_000, None);
    let strait = (0..4).map(|row| at(14, row)).collect();
    make_sea(&mut bundle, "strait", strait);

    let plan = directives(&start(bundle));

    assert_eq!(plan.national_focus, None);
    assert_eq!(
        plan.theater_directives[0].posture,
        OperationalPosture::Balanced
    );
}

/// Builds two British theatres that are equally far from Berlin, their only target.
fn two_equal_theaters() -> ScenarioBundle {
    let mut bundle = front_bundle(16, 4);
    add_theater(&mut bundle, "uk", "uk_second");
    add_ground_unit(&mut bundle, "first", INFANTRY, UK_MAIN, at(12, 0));
    add_ground_unit(&mut bundle, "second", INFANTRY, "uk_second", at(12, 1));
    let berlin = at(15, 0);
    assert_eq!(
        hex_distance(at(12, 0), berlin),
        hex_distance(at(12, 1), berlin),
        "fixture: both units are equally far from Berlin"
    );
    bundle
}

/// Two theatres with equally good targets: every seed gives the same answer twice, and over many
/// seeds each of the two is drawn.
#[test]
fn equal_scores_are_broken_by_a_repeatable_draw_from_the_seed() {
    let engine = start(two_equal_theaters());

    let mut drawn = BTreeSet::new();
    for match_seed in 0..32 {
        let input = PlannerInput {
            match_seed,
            ..planner_input(&engine)
        };
        let plan = directives_for(&input);
        assert_eq!(plan, directives_for(&input), "seed {match_seed}");
        let efforts = main_efforts(&plan);
        assert_eq!(efforts.len(), 1, "seed {match_seed}: {efforts:?}");
        drawn.insert(efforts[0].to_owned());
    }

    assert_eq!(drawn.len(), 2, "{drawn:?}");
}

/// Copies the staff topology of a running game with only the British roles that `is_kept` accepts.
fn topology_with_british_roles(
    engine: &TurnEngine,
    is_kept: fn(&RoleBindingDef) -> bool,
) -> RoleTopology {
    let mut role_topology = planner_input(engine).role_topology.clone();
    let britain = role_topology.major_powers.get_mut("uk").expect("fixture");
    britain.roles.retain(|_, binding| is_kept(binding));
    role_topology
}

/// A theatre whose commander role the topology does not bind gets an identifier that is no role of
/// the power and that `plan_theater` accepts.
#[test]
fn a_theatre_without_commander_gets_a_derived_role() {
    let engine = start(duel(at(12, 0), 10_000, None));
    let role_topology = topology_with_british_roles(&engine, |binding| {
        binding.command_node_id.as_str() != UK_MAIN
    });
    let bound_roles = &role_topology.major_powers["uk"].roles;
    let input = PlannerInput {
        role_topology: &role_topology,
        ..planner_input(&engine)
    };

    let plan = directives_for(&input);

    let directive = &plan.theater_directives[0];
    assert_eq!(directive.theater_command_id, slug(UK_MAIN));
    assert!(!bound_roles.contains_key(&directive.role_id));
    let orders = plan_theater(&input, directive, None).expect("the derived role can be planned");
    let ground_plan = orders.plan.and_then(|bundle| bundle.operational);
    let ground_plan = ground_plan.expect("the theatre attacks Berlin");
    assert_eq!(ground_plan.role_id, directive.role_id);
}

/// A topology that binds no high-command role still lets the main effort be drawn.
#[test]
fn a_power_without_a_high_command_role_draws_its_main_effort() {
    let engine = start(two_equal_theaters());
    let role_topology = topology_with_british_roles(&engine, |binding| {
        binding.archetype != RoleArchetype::HighCommand
    });
    let input = PlannerInput {
        role_topology: &role_topology,
        ..planner_input(&engine)
    };

    assert_eq!(main_efforts(&directives_for(&input)).len(), 1);
}

/// A main effort needs a score: with two targets the one with victory points beats a nearer one.
#[test]
fn victory_points_outweigh_a_slightly_shorter_way() {
    let mut bundle = duel(at(12, 1), 10_000, None);
    give_hexes(&mut bundle, "germany", vec![at(14, 2)]);
    assert_eq!(hex_mut(&mut bundle, at(14, 2)).victory_points, 0);

    assert_eq!(directives(&start(bundle)).national_focus, Some(at(15, 0)));
}
