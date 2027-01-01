//! Competence checks against thresholds (design §2.2.3, §2.3.2; G-5).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{CompetenceResult, CompetenceThresholds, GameRecord, GymErrorCode, check_competence};
use common::milestones::no_thresholds;
use common::records::{
    add_undefended_loss, british_turn, quiet_record, remove_british_turn, stopped_at_round_limit,
};
use common::scenario::UK;

/// Changes a record in one respect.
type RecordChange = fn(&mut GameRecord);

/// Returns what `check` said about Britain after a quiet war of twelve rounds with `change`.
fn british_result(
    check: &str,
    change: RecordChange,
    thresholds: &CompetenceThresholds,
) -> CompetenceResult {
    let mut record = stopped_at_round_limit(quiet_record(12));
    change(&mut record);
    check_competence(&record, thresholds)
        .expect("the record fits the thresholds")
        .into_iter()
        .find(|result| result.major_power_id.as_str() == UK && result.check == check)
        .unwrap_or_else(|| panic!("no result of {check} for Britain"))
}

/// Sets every threshold to `limit`, except that five attacks are enough for an exchange and that
/// contact needs twelve rounds at war.
fn every_limit_at(limit: u32) -> CompetenceThresholds {
    let percent = Some(i64::from(limit));
    CompetenceThresholds {
        min_exchange_percent: percent,
        min_attacks_for_exchange: Some(5),
        max_ten_round_own_turn_loss_percent: percent,
        max_unspent_capacity_percent: percent,
        min_supported_attack_percent: percent,
        max_rear_idle_ground_percent: percent,
        max_victory_hexes_lost_undefended_with_rear_idle_units: Some(limit),
        max_rounds_to_land_contact: Some(limit),
        min_rounds_at_war_for_land_contact: Some(12),
        ..no_thresholds()
    }
}

/// Lets Britain lose 200 and destroy 150 in five attacks.
fn fight_at_a_loss(record: &mut GameRecord) {
    let turn = british_turn(record, 1);
    turn.ground_attacks = 5;
    turn.own_turn_ground_strength_lost = 200;
    turn.own_turn_enemy_ground_strength_destroyed = 150;
}

/// Takes the land contact from the British turns of `rounds`.
fn lose_contact(record: &mut GameRecord, rounds: std::ops::RangeInclusive<u32>) {
    for round in rounds {
        british_turn(record, round).land_contact = false;
    }
}

/// Every check with a change that gives its measure a known value, that value, and the nearest
/// limit that the value misses.
const MEASURED: [(&str, RecordChange, u32, u32); 7] = [
    ("exchange", fight_at_a_loss, 75, 76),
    (
        "ten_round_loss",
        |record| british_turn(record, 1).own_turn_ground_strength_lost = 1_000,
        10,
        9,
    ),
    (
        "unspent_capacity",
        |record| {
            for round in 1..=12 {
                british_turn(record, round).capacity_unspent = Some(25);
            }
        },
        25,
        24,
    ),
    (
        "supported_attacks",
        |record| {
            let turn = british_turn(record, 1);
            turn.ground_attack_air_wings = 1;
            turn.ground_attacks = 2;
            turn.supported_ground_attacks = 1;
        },
        50,
        51,
    ),
    (
        "rear_idle_units",
        |record| {
            for round in 1..=12 {
                british_turn(record, round).rear_idle_ground_units = 1;
            }
        },
        10,
        9,
    ),
    (
        "undefended_losses",
        |record| add_undefended_loss(record, 2, 1),
        1,
        0,
    ),
    ("land_contact", |record| lose_contact(record, 2..=4), 3, 2),
];

/// Every check passes when its measure is exactly at the limit, and fails when it just misses it.
#[test]
fn check_passes_at_its_limit_and_fails_beyond() {
    for (check, change, value, missed_limit) in MEASURED {
        for (limit, passed) in [(value, true), (missed_limit, false)] {
            let result = british_result(check, change, &every_limit_at(limit));
            assert!(result.applies, "{check} at {limit}: {result:?}");
            assert_eq!(result.passed, passed, "{check} at {limit}");
            assert_eq!(result.value, Some(i64::from(value)), "{check} at {limit}");
            assert_eq!(result.limit, Some(i64::from(limit)), "{check} at {limit}");
        }
    }
}

/// Without thresholds no check applies, and every check is still listed.
#[test]
fn no_check_applies_without_thresholds() {
    for (check, change, _, _) in MEASURED {
        let result = british_result(check, change, &no_thresholds());
        assert!(!result.applies, "{check}");
    }
}

/// A check with two thresholds does not apply when one of them is absent.
#[test]
fn check_with_half_of_its_thresholds_does_not_apply() {
    let without = |remove: fn(&mut CompetenceThresholds)| {
        let mut thresholds = every_limit_at(1);
        remove(&mut thresholds);
        thresholds
    };
    let cases = [
        (
            "exchange",
            without(|thresholds| thresholds.min_attacks_for_exchange = None),
        ),
        (
            "exchange",
            without(|thresholds| thresholds.min_exchange_percent = None),
        ),
        (
            "land_contact",
            without(|thresholds| thresholds.min_rounds_at_war_for_land_contact = None),
        ),
        (
            "land_contact",
            without(|thresholds| thresholds.max_rounds_to_land_contact = None),
        ),
    ];
    for (check, thresholds) in cases {
        let change: RecordChange = |record| {
            fight_at_a_loss(record);
            lose_contact(record, 2..=4);
        };
        let result = british_result(check, change, &thresholds);
        assert!(!result.applies, "{thresholds:?}");
    }
}

/// A check whose precondition does not hold does not apply.
#[test]
fn check_without_its_precondition_does_not_apply() {
    let cases: [(&str, &str, RecordChange); 5] = [
        ("exchange", "too few attacks", |record| {
            fight_at_a_loss(record);
            british_turn(record, 1).ground_attacks = 4;
        }),
        ("exchange", "no own loss", |record| {
            british_turn(record, 1).ground_attacks = 5;
        }),
        ("supported_attacks", "no wing", fight_at_a_loss),
        ("land_contact", "too short a war", |record| {
            british_turn(record, 1).at_war = false;
            lose_contact(record, 2..=12);
        }),
        ("land_contact", "always in contact", |_| {}),
    ];
    for (check, case, change) in cases {
        let result = british_result(check, change, &every_limit_at(1));
        assert!(!result.applies, "{check}, {case}: {result:?}");
    }
}

/// Contact that never followed is a failure without a value once the deadline has passed, and no
/// verdict when the game ended first. Ten rounds follow the first one without contact.
#[test]
fn contact_that_never_follows_fails_only_past_the_deadline() {
    let never_regain_contact: RecordChange = |record| lose_contact(record, 2..=12);
    for limit in [9, 10] {
        let thresholds = every_limit_at(limit);
        let result = british_result("land_contact", never_regain_contact, &thresholds);
        assert!(result.applies && !result.passed, "{result:?}");
        assert_eq!((result.value, result.limit), (None, Some(limit.into())));
    }
    let result = british_result("land_contact", never_regain_contact, &every_limit_at(11));
    assert!(!result.applies, "{result:?}");
}

/// A check whose measure is absent does not apply although its thresholds are there.
#[test]
fn check_without_a_measure_does_not_apply() {
    let take_no_turn: RecordChange = |record| {
        for round in 1..=12 {
            remove_british_turn(record, round);
        }
    };
    for check in [
        "exchange",
        "ten_round_loss",
        "unspent_capacity",
        "supported_attacks",
        "rear_idle_units",
        "land_contact",
    ] {
        let result = british_result(check, take_no_turn, &every_limit_at(0));
        assert!(!result.applies, "{check}");
    }
}

/// A record played with other values than the file's is refused, and the message names the key and
/// both values.
#[test]
fn record_played_with_other_values_is_refused() {
    let other_reach = CompetenceThresholds {
        land_contact_reach: 17,
        ..no_thresholds()
    };
    let other_wing_value = CompetenceThresholds {
        support_wing_min_ground_attack: 23,
        ..no_thresholds()
    };
    let cases = [
        (other_reach, ["land_contact_reach", "6", "17"]),
        (
            other_wing_value,
            ["support_wing_min_ground_attack", "1", "23"],
        ),
    ];
    for (thresholds, tokens) in cases {
        let error = check_competence(&quiet_record(2), &thresholds).expect_err(tokens[0]);
        assert_eq!(error.code, GymErrorCode::BadArguments, "{tokens:?}");
        for token in tokens {
            assert!(error.message.contains(token), "{}", error.message);
        }
    }
}
