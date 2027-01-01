//! Reading of milestone files (design §2.4; G-4).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use ai_gym::{
    CompetenceThresholds, Expectations, GymError, GymErrorCode, MilestoneCondition,
    load_expectations,
};
use common::milestones::no_thresholds;
use common::scenario::{
    BELGIUM, BERLIN, GERMANY, LONDON, OSTEND, UK, add_belgium, border_bundle, major, minor,
    static_scenario,
};
use common::scratch::ScratchDirectory;
use sim_core::PlayableSide::{Allies, Axis};

/// Loads `text` as the milestone file of the border war with Belgium.
fn load(text: &str) -> Result<Expectations, GymError> {
    let mut bundle = border_bundle();
    add_belgium(&mut bundle);
    let directory = ScratchDirectory::new();
    let path = directory.write("milestones.toml", text);
    load_expectations(&path, &static_scenario(bundle))
}

/// Wraps one condition into the milestone file of the milestone `M-7`.
fn with_condition(condition: &str) -> String {
    format!("[[milestone]]\nid = \"M-7\"\ntext = \"Something\"\nconditions = [{condition}]\n")
}

/// Every kind of condition is read with its own keys.
#[test]
fn every_condition_kind_is_read() {
    let cases = [
        (
            r#"{ kind = "capitulates", nations = [{ kind = "minor", id = "belgium" }, { kind = "major", id = "germany" }], from_round = 2, to_round = 5 }"#,
            MilestoneCondition::Capitulates {
                nations: vec![minor(BELGIUM), major(GERMANY)],
                from_round: 2,
                to_round: 5,
            },
        ),
        (
            r#"{ kind = "never_capitulates", nation = { kind = "major", id = "uk" } }"#,
            MilestoneCondition::NeverCapitulates { nation: major(UK) },
        ),
        (
            r#"{ kind = "side_holds", side = "axis", hexes = [{ x = 9, y = 1 }, { x = 19, y = 0 }], at_round = 4 }"#,
            MilestoneCondition::SideHolds {
                side: Axis,
                hexes: vec![OSTEND, BERLIN],
                at_round: 4,
            },
        ),
        (
            r#"{ kind = "side_never_holds", side = "axis", hexes = [{ x = 0, y = 0 }] }"#,
            MilestoneCondition::SideNeverHolds {
                side: Axis,
                hexes: vec![LONDON],
            },
        ),
        (
            r#"{ kind = "side_regains", side = "allies", hex = { x = 9, y = 1 }, from_round = 3, to_round = 3 }"#,
            MilestoneCondition::SideRegains {
                side: Allies,
                hex: OSTEND,
                from_round: 3,
                to_round: 3,
            },
        ),
        (
            r#"{ kind = "score_peaks", side = "allies", from_round = 6, to_round = 9, at_least_percent_of_start = 110 }"#,
            MilestoneCondition::ScorePeaks {
                side: Allies,
                from_round: 6,
                to_round: 9,
                at_least_percent_of_start: 110,
            },
        ),
        (
            r#"{ kind = "victor", side = "allies" }"#,
            MilestoneCondition::Victor { side: Allies },
        ),
    ];
    for (text, condition) in cases {
        let expectations = load(&with_condition(text)).expect(text);
        assert_eq!(expectations.milestones[0].conditions, [condition], "{text}");
    }
}

/// A file keeps the order, identifiers and texts of its milestones; without a competence table
/// there are no thresholds.
#[test]
fn milestones_keep_their_order_and_texts() {
    let text = ["M-2", "M-1"].map(|id| {
        format!(
            "[[milestone]]\nid = \"{id}\"\ntext = \"Text of {id}\"\nconditions = [{{ kind = \"victor\", side = \"axis\" }}]\n"
        )
    });
    let expectations = load(&text.concat()).expect("a sound file");
    let milestones: Vec<_> = expectations
        .milestones
        .iter()
        .map(|milestone| (milestone.id.as_str(), milestone.text.as_str()))
        .collect();
    assert_eq!(milestones, [("M-2", "Text of M-2"), ("M-1", "Text of M-1")]);
    assert_eq!(expectations.competence, None);
}

/// Every threshold key is read into the field of its name.
#[test]
fn every_threshold_key_is_read() {
    let text = "[competence]
min_exchange_percent = 75
min_attacks_for_exchange = 20
max_ten_round_own_turn_loss_percent = 40
max_unspent_capacity_percent = 10
min_supported_attack_percent = 50
max_rear_idle_ground_percent = 15
max_victory_hexes_lost_undefended_with_rear_idle_units = 2
max_rounds_to_land_contact = 30
min_rounds_at_war_for_land_contact = 12
land_contact_reach = 4
support_wing_min_ground_attack = 9
";
    let expected = CompetenceThresholds {
        min_exchange_percent: Some(75),
        min_attacks_for_exchange: Some(20),
        max_ten_round_own_turn_loss_percent: Some(40),
        max_unspent_capacity_percent: Some(10),
        min_supported_attack_percent: Some(50),
        max_rear_idle_ground_percent: Some(15),
        max_victory_hexes_lost_undefended_with_rear_idle_units: Some(2),
        max_rounds_to_land_contact: Some(30),
        min_rounds_at_war_for_land_contact: Some(12),
        land_contact_reach: 4,
        support_wing_min_ground_attack: 9,
    };
    let expectations = load(text).expect("a sound file");
    assert_eq!(expectations.competence, Some(expected));
}

/// Thresholds are optional, and the two values used in play have their defaults.
#[test]
fn absent_thresholds_are_absent_and_play_values_have_defaults() {
    let expectations = load("[competence]\n").expect("a sound file");
    assert_eq!(expectations.competence, Some(no_thresholds()));
}

/// A condition that says something impossible is refused, and the message names its milestone or
/// the key at fault.
#[test]
fn impossible_condition_is_refused_by_name() {
    let cases = [
        (
            "unknown kind",
            r#"{ kind = "conquers", side = "axis" }"#,
            "conquers",
        ),
        (
            "unknown key",
            r#"{ kind = "victor", side = "axis", by_round = 3 }"#,
            "by_round",
        ),
        (
            "missing key",
            r#"{ kind = "side_holds", side = "axis", hexes = [{ x = 0, y = 0 }] }"#,
            "at_round",
        ),
        (
            "neutral side",
            r#"{ kind = "victor", side = "neutral" }"#,
            "side",
        ),
        ("no condition", "", "conditions"),
        (
            "unknown nation",
            r#"{ kind = "never_capitulates", nation = { kind = "major", id = "atlantis" } }"#,
            "nation",
        ),
        (
            "unknown nation in a list",
            r#"{ kind = "capitulates", nations = [{ kind = "minor", id = "uk" }], from_round = 1, to_round = 2 }"#,
            "nations",
        ),
    ];
    for (case, condition, key) in cases {
        assert_condition_refused(case, condition, key);
    }
}

/// Asserts that `condition` is refused with a message that names its milestone or `key`.
fn assert_condition_refused(case: &str, condition: &str, key: &str) {
    let error = load(&with_condition(condition)).expect_err(case);
    assert_eq!(error.code, GymErrorCode::ExpectationsLoad, "{case}");
    assert!(
        error.message.contains("M-7") || error.message.contains(key),
        "{case}: {}",
        error.message
    );
}

/// A window that ends before it starts is refused in every kind that has one.
#[test]
fn reversed_window_is_refused_in_every_kind() {
    let conditions = [
        r#"{ kind = "capitulates", nations = [{ kind = "major", id = "uk" }], from_round = 5, to_round = 4 }"#,
        r#"{ kind = "side_regains", side = "axis", hex = { x = 9, y = 1 }, from_round = 5, to_round = 4 }"#,
        r#"{ kind = "score_peaks", side = "axis", from_round = 5, to_round = 4, at_least_percent_of_start = 1 }"#,
    ];
    for condition in conditions {
        assert_condition_refused(condition, condition, "to_round");
    }
}

/// A hex that is not on the map, or that has no victory points, is refused in every kind that
/// names hexes.
#[test]
fn unusable_hex_is_refused_in_every_kind() {
    let conditions = [
        r#"{ kind = "side_holds", side = "axis", hexes = [HEX], at_round = 1 }"#,
        r#"{ kind = "side_never_holds", side = "axis", hexes = [HEX] }"#,
        r#"{ kind = "side_regains", side = "axis", hex = HEX, from_round = 1, to_round = 2 }"#,
    ];
    for hex in ["{ x = 20, y = 0 }", "{ x = 1, y = 0 }"] {
        for condition in conditions {
            let condition = condition.replace("HEX", hex);
            assert_condition_refused(&condition, &condition, "hex");
        }
    }
}

/// A file that is no TOML is refused.
#[test]
fn file_that_is_no_toml_is_refused() {
    let error = load("[[milestone\n").expect_err("the bracket stays open");
    assert_eq!(error.code, GymErrorCode::ExpectationsLoad);
}

/// An unknown key outside a condition is refused by its name.
#[test]
fn unknown_key_is_refused_by_name() {
    let sound = with_condition(r#"{ kind = "victor", side = "axis" }"#);
    let cases = [
        ("file", format!("surprise = 1\n{sound}")),
        ("milestone", format!("{sound}surprise = 1\n")),
        (
            "competence table",
            "[competence]\nsurprise = 1\n".to_owned(),
        ),
    ];
    for (case, text) in cases {
        let error = load(&text).expect_err(case);
        assert_eq!(error.code, GymErrorCode::ExpectationsLoad, "{case}");
        assert!(
            error.message.contains("surprise"),
            "{case}: {}",
            error.message
        );
    }
}

/// A file that does not exist is refused.
#[test]
fn missing_file_is_refused() {
    let directory = ScratchDirectory::new();
    let path = directory.path().join("nothing.toml");
    let error =
        load_expectations(&path, &static_scenario(border_bundle())).expect_err("no such file");
    assert_eq!(error.code, GymErrorCode::ExpectationsLoad);
}
