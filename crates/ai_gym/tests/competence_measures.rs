//! Competence measures on hand-made records with known figures (design §2.3.2; G-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{GameRecord, PowerCompetence, measure_competence};
use common::records::{
    add_undefended_loss, british_turn, quiet_record, remove_british_turn, stopped_at_round_limit,
};
use common::scenario::UK;

/// Changes a record in one respect.
type Change = fn(&mut GameRecord);

/// Returns the British measures of a quiet war of `rounds` rounds after `change`.
fn measure_british(rounds: u32, change: Change) -> PowerCompetence {
    let mut record = stopped_at_round_limit(quiet_record(rounds));
    change(&mut record);
    measure_competence(&record)
        .into_iter()
        .find(|measures| measures.major_power_id.as_str() == UK)
        .expect("Britain has measures")
}

/// Every major power of the record has one entry, and a minor nation has none.
#[test]
fn every_major_power_has_one_entry() {
    let mut powers: Vec<_> = measure_competence(&quiet_record(2))
        .iter()
        .map(|measures| measures.major_power_id.as_str().to_owned())
        .collect();
    powers.sort();
    assert_eq!(powers, ["germany", "uk"]);
}

/// The exchange compares what was destroyed with what was lost over the whole game.
#[test]
fn exchange_is_destroyed_over_lost_strength() {
    let measures = measure_british(3, |record| {
        british_turn(record, 1).own_turn_ground_strength_lost = 300;
        british_turn(record, 1).own_turn_enemy_ground_strength_destroyed = 150;
        british_turn(record, 3).own_turn_ground_strength_lost = 100;
        british_turn(record, 3).own_turn_enemy_ground_strength_destroyed = 450;
    });
    assert_eq!(measures.exchange_percent, Some(150));
}

/// Without an own loss there is no exchange.
#[test]
fn exchange_is_absent_without_an_own_loss() {
    let measures = measure_british(3, |record| {
        british_turn(record, 1).own_turn_enemy_ground_strength_destroyed = 150;
    });
    assert_eq!(measures.exchange_percent, None);
}

/// The worst ten rounds are a full window of a long game, the whole of a short game, and never a
/// window without a base.
#[test]
fn ten_round_loss_is_that_of_the_worst_window() {
    let cases: [(&str, u32, Change, Option<i64>); 6] = [
        (
            "the ten rounds of one window",
            12,
            |record| {
                british_turn(record, 3).own_turn_ground_strength_lost = 2_000;
                british_turn(record, 12).own_turn_ground_strength_lost = 3_000;
            },
            Some(50),
        ),
        (
            "eleven rounds apart",
            12,
            |record| {
                british_turn(record, 1).own_turn_ground_strength_lost = 2_000;
                british_turn(record, 11).own_turn_ground_strength_lost = 3_000;
            },
            Some(30),
        ),
        (
            "a short game is one window",
            4,
            |record| {
                british_turn(record, 1).ground_strength = 20_000;
                british_turn(record, 2).ground_strength = 1_000;
                british_turn(record, 2).own_turn_ground_strength_lost = 1_000;
                british_turn(record, 4).own_turn_ground_strength_lost = 1_000;
            },
            Some(10),
        ),
        (
            "a window without a base is skipped",
            11,
            |record| {
                british_turn(record, 1).ground_strength = 0;
                british_turn(record, 1).own_turn_ground_strength_lost = 9_000;
                british_turn(record, 2).own_turn_ground_strength_lost = 1_000;
            },
            Some(10),
        ),
        (
            "a window whose first round has no row is skipped",
            11,
            |record| {
                remove_british_turn(record, 1);
                british_turn(record, 2).own_turn_ground_strength_lost = 1_000;
            },
            Some(10),
        ),
        (
            "no window with a base",
            4,
            |record| british_turn(record, 1).ground_strength = 0,
            None,
        ),
    ];
    for (case, rounds, change, expected) in cases {
        let measures = measure_british(rounds, change);
        assert_eq!(
            measures.worst_ten_round_own_turn_loss_percent, expected,
            "{case}"
        );
    }
}

/// Only rounds at war in which the power holds its capital and has both figures count for the
/// unspent capacity.
#[test]
fn unspent_capacity_counts_the_rounds_at_war_with_the_capital() {
    let cases: [(&str, Change, Option<i64>); 5] = [
        (
            "two rounds together",
            |record| {
                british_turn(record, 1).capacity_available = Some(300);
                british_turn(record, 2).capacity_unspent = Some(100);
            },
            Some(25),
        ),
        (
            "a round at peace",
            |record| {
                british_turn(record, 1).at_war = false;
                british_turn(record, 1).capacity_unspent = Some(100);
            },
            Some(0),
        ),
        (
            "a round without the capital",
            |record| {
                british_turn(record, 1).holds_capital = false;
                british_turn(record, 1).capacity_unspent = Some(100);
            },
            Some(0),
        ),
        (
            "a round without figures",
            |record| {
                british_turn(record, 2).capacity_available = None;
                british_turn(record, 2).capacity_unspent = None;
                british_turn(record, 1).capacity_unspent = Some(50);
            },
            Some(50),
        ),
        (
            "no capacity at all",
            |record| {
                british_turn(record, 1).capacity_available = Some(0);
                british_turn(record, 2).capacity_available = Some(0);
            },
            None,
        ),
    ];
    for (case, change, expected) in cases {
        let measures = measure_british(2, change);
        assert_eq!(measures.unspent_capacity_percent, expected, "{case}");
    }
}

/// Supported attacks count over the turns with both a ground-attack wing and an attack.
#[test]
fn supported_attacks_count_only_turns_with_a_ground_attack_wing() {
    let measures = measure_british(3, |record| {
        british_turn(record, 1).ground_attack_air_wings = 1;
        british_turn(record, 1).ground_attacks = 4;
        british_turn(record, 1).supported_ground_attacks = 1;
        british_turn(record, 2).ground_attacks = 7;
        british_turn(record, 3).ground_attack_air_wings = 2;
    });
    assert_eq!(measures.supported_attack_percent, Some(25));
    assert_eq!(measures.ground_attacks, 11);
}

/// Without a turn that has a ground-attack wing and an attack there is no share of support.
#[test]
fn supported_attacks_are_absent_without_a_wing() {
    let measures = measure_british(1, |record| {
        british_turn(record, 1).ground_attacks = 7;
    });
    assert_eq!(measures.supported_attack_percent, None);
}

/// Idle units in the rear count over the rounds at war.
#[test]
fn rear_idle_units_count_only_rounds_at_war() {
    let measures = measure_british(3, |record| {
        british_turn(record, 1).at_war = false;
        british_turn(record, 1).rear_idle_ground_units = 10;
        british_turn(record, 2).rear_idle_ground_units = 3;
        british_turn(record, 3).rear_idle_ground_units = 1;
    });
    assert_eq!(measures.rear_idle_ground_percent, Some(20));
}

/// Without ground units at war there is no share of idle ones.
#[test]
fn rear_idle_units_are_absent_without_ground_units() {
    let measures = measure_british(1, |record| british_turn(record, 1).ground_units = 0);
    assert_eq!(measures.rear_idle_ground_percent, None);
}

/// Undefended losses count only when the power had idle units in the rear.
#[test]
fn undefended_losses_count_only_with_idle_units() {
    let measures = measure_british(3, |record| {
        add_undefended_loss(record, 1, 0);
        add_undefended_loss(record, 2, 1);
        add_undefended_loss(record, 3, 5);
    });
    assert_eq!(
        measures.victory_hexes_lost_undefended_with_rear_idle_units,
        2
    );
}

/// The counts of rounds read the flags of the rows, and contact is looked for only after the first
/// round at war without it.
#[test]
fn land_contact_rounds_follow_the_first_round_without_contact() {
    let measures = measure_british(6, |record| {
        british_turn(record, 1).at_war = false;
        for round in [1, 3, 4] {
            british_turn(record, round).land_contact = false;
        }
    });
    assert_eq!(measures.rounds_at_war, 5);
    assert_eq!(measures.rounds_with_land_contact, 3);
    assert_eq!(measures.first_round_at_war_without_land_contact, Some(3));
    assert_eq!(measures.first_round_with_land_contact_after_that, Some(5));
}

/// A power that always had contact at war has neither round.
#[test]
fn power_in_constant_contact_has_no_contact_rounds() {
    let measures = measure_british(3, |_| {});
    assert_eq!(measures.first_round_at_war_without_land_contact, None);
    assert_eq!(measures.first_round_with_land_contact_after_that, None);
}
