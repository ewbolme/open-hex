//! Integration tests for `evaluate_condition` across all 10 `ConditionExpr` variants, boolean
//! combinator truth tables, full-AST pre-validation, invalid IDs/bounds/keys/dates, sea-hex
//! ownership, and 1-based `MAX_CONDITION_DEPTH` enforcement across `Not`, `All`, and `Any`
//! (`G-4`, `INV-1`).

mod common;

use campaign_and_events::{CampaignErrorCode, MAX_CONDITION_DEPTH, evaluate_condition};
use common::{campaign_sandbox_world, major_nation, minor_nation, sandbox_hex_id, slug};
use sim_core::{ConditionExpr, HexCoord, PlayableSide};

/// Wraps `leaf` in `wrapper_count` nested `ConditionExpr::Not` layers.
fn wrap_with_not(leaf: ConditionExpr, wrapper_count: usize) -> ConditionExpr {
    let mut current = leaf;
    for _ in 0..wrapper_count {
        current = ConditionExpr::Not {
            condition: Box::new(current),
        };
    }
    current
}

/// Wraps `leaf` in `wrapper_count` nested single-child `ConditionExpr::All` layers.
fn wrap_with_all(leaf: ConditionExpr, wrapper_count: usize) -> ConditionExpr {
    let mut current = leaf;
    for _ in 0..wrapper_count {
        current = ConditionExpr::All {
            conditions: vec![current],
        };
    }
    current
}

/// Wraps `leaf` in `wrapper_count` nested single-child `ConditionExpr::Any` layers.
fn wrap_with_any(leaf: ConditionExpr, wrapper_count: usize) -> ConditionExpr {
    let mut current = leaf;
    for _ in 0..wrapper_count {
        current = ConditionExpr::Any {
            conditions: vec![current],
        };
    }
    current
}

/// Verifies [`evaluate_condition`] across all 10 `ConditionExpr` variants for both true and false
/// outcomes, including boolean combinators, `TurnAtLeast`/`DateAtLeast` below/equal/above bounds,
/// sea-hex `HexControlledBy == Ok(false)`, capitulated hex owners, and `AlignmentAtLeast` edge
/// cases (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_evaluates_all_ten_variants_across_true_and_false_states() {
    let mut world = campaign_sandbox_world(104);
    world
        .set_decision_flag("lend_lease_active", true)
        .expect("set lend_lease_active flag");
    world
        .capitulate_nation(&minor_nation("belgium"))
        .expect("capitulate Belgium");
    world
        .advance_turn(2, PlayableSide::Allies, slug("uk"))
        .expect("advance to Turn 2 (1939-09-15)");

    let cases = [
        (
            "TurnAtLeast strictly below current turn",
            ConditionExpr::TurnAtLeast { turn: 1 },
            true,
        ),
        (
            "TurnAtLeast equal to current turn",
            ConditionExpr::TurnAtLeast { turn: 2 },
            true,
        ),
        (
            "TurnAtLeast above current turn",
            ConditionExpr::TurnAtLeast { turn: 3 },
            false,
        ),
        (
            "DateAtLeast one day before Turn 2 date (1939-09-14)",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 9,
                day: 14,
            },
            true,
        ),
        (
            "DateAtLeast exact Turn 2 date (1939-09-15)",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 9,
                day: 15,
            },
            true,
        ),
        (
            "DateAtLeast one day after Turn 2 date (1939-09-16)",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 9,
                day: 16,
            },
            false,
        ),
        (
            "HexControlledBy active Allies hex",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(0, 0),
                side: slug("allies"),
            },
            true,
        ),
        (
            "HexControlledBy opposing Axis hex returns false for Allies",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(11, 0),
                side: slug("allies"),
            },
            false,
        ),
        (
            "HexControlledBy capitulated owner returns false",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(1, 2),
                side: slug("allies"),
            },
            false,
        ),
        (
            "HexControlledBy unowned land hex returns false",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(5, 2),
                side: slug("allies"),
            },
            false,
        ),
        (
            "HexControlledBy valid in-bounds sea hex evaluates Ok(false)",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(3, 5),
                side: slug("allies"),
            },
            false,
        ),
        (
            "NationBelligerent belligerent UK",
            ConditionExpr::NationBelligerent {
                nation: major_nation("uk"),
            },
            true,
        ),
        (
            "NationBelligerent pre-war USA",
            ConditionExpr::NationBelligerent {
                nation: major_nation("usa"),
            },
            false,
        ),
        (
            "NationBelligerent unspawned Poland",
            ConditionExpr::NationBelligerent {
                nation: minor_nation("poland"),
            },
            false,
        ),
        (
            "NationCapitulated capitulated Belgium",
            ConditionExpr::NationCapitulated {
                nation: minor_nation("belgium"),
            },
            true,
        ),
        (
            "NationCapitulated active Canada",
            ConditionExpr::NationCapitulated {
                nation: minor_nation("canada"),
            },
            false,
        ),
        (
            "NationCapitulated unspawned Poland",
            ConditionExpr::NationCapitulated {
                nation: minor_nation("poland"),
            },
            false,
        ),
        (
            "DecisionFlagSet true when flag is set",
            ConditionExpr::DecisionFlagSet {
                flag: "lend_lease_active".to_owned(),
            },
            true,
        ),
        (
            "DecisionFlagSet false when flag is unset",
            ConditionExpr::DecisionFlagSet {
                flag: "barbarossa_launched".to_owned(),
            },
            false,
        ),
        (
            "AlignmentAtLeast aligned Canada equals 10_000 toward Allies",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("canada"),
                side: PlayableSide::Allies,
                threshold_bps: 10_000,
            },
            true,
        ),
        (
            "AlignmentAtLeast aligned Canada is false toward Axis even at threshold 0",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("canada"),
                side: PlayableSide::Axis,
                threshold_bps: 0,
            },
            false,
        ),
        (
            "AlignmentAtLeast unaligned Norway strictly below Allies 2_500",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 2_499,
            },
            true,
        ),
        (
            "AlignmentAtLeast unaligned Norway at exact Allies 2_500",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 2_500,
            },
            true,
        ),
        (
            "AlignmentAtLeast unaligned Norway above Allies 2_500",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 2_501,
            },
            false,
        ),
        (
            "AlignmentAtLeast unaligned Norway at threshold 0 toward Axis is true",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Axis,
                threshold_bps: 0,
            },
            true,
        ),
        (
            "AlignmentAtLeast unaligned Norway at threshold 1 toward Axis is false",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Axis,
                threshold_bps: 1,
            },
            false,
        ),
        (
            "AlignmentAtLeast unspawned Poland is false even at threshold 0",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("poland"),
                side: PlayableSide::Allies,
                threshold_bps: 0,
            },
            false,
        ),
        (
            "AlignmentAtLeast capitulated Belgium is false even at threshold 0",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("belgium"),
                side: PlayableSide::Allies,
                threshold_bps: 0,
            },
            false,
        ),
        (
            "All conjunction true when all children hold",
            ConditionExpr::All {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 2 },
                    ConditionExpr::DecisionFlagSet {
                        flag: "lend_lease_active".to_owned(),
                    },
                ],
            },
            true,
        ),
        (
            "All conjunction false when second child fails",
            ConditionExpr::All {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 2 },
                    ConditionExpr::TurnAtLeast { turn: 99 },
                ],
            },
            false,
        ),
        (
            "Any disjunction true when first child holds",
            ConditionExpr::Any {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 2 },
                    ConditionExpr::TurnAtLeast { turn: 99 },
                ],
            },
            true,
        ),
        (
            "Any disjunction true when second child holds",
            ConditionExpr::Any {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 10 },
                    ConditionExpr::NationBelligerent {
                        nation: major_nation("germany"),
                    },
                ],
            },
            true,
        ),
        (
            "Any disjunction false when all children fail",
            ConditionExpr::Any {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 10 },
                    ConditionExpr::TurnAtLeast { turn: 20 },
                ],
            },
            false,
        ),
        (
            "Not negation inverts false child to true",
            ConditionExpr::Not {
                condition: Box::new(ConditionExpr::NationBelligerent {
                    nation: major_nation("usa"),
                }),
            },
            true,
        ),
        (
            "Not negation inverts true child to false",
            ConditionExpr::Not {
                condition: Box::new(ConditionExpr::TurnAtLeast { turn: 2 }),
            },
            false,
        ),
    ];

    for (label, condition, expected_result) in cases {
        let actual_result = evaluate_condition(&world, &condition).expect(label);
        assert_eq!(actual_result, expected_result, "{label}");
    }

    // Verify neutral minor with `alignment: None` satisfies threshold_bps == 0 and fails >= 1.
    world
        .set_minor_alignment(&slug("norway"), None)
        .expect("clear Norway alignment to None");
    assert!(
        world.diplomacy_weather().minor_nations["norway"]
            .alignment
            .is_none()
    );
    assert!(
        evaluate_condition(
            &world,
            &ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 0,
            },
        )
        .expect("zero threshold on None alignment")
    );
    assert!(
        !evaluate_condition(
            &world,
            &ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 1,
            },
        )
        .expect("positive threshold on None alignment")
    );
    assert_eq!(
        world.hex_dynamic(sandbox_hex_id(3, 5)).expect("sea").owner,
        None
    );
}

/// Verifies [`evaluate_condition`] pre-validates the full AST before boolean short-circuiting so
/// malformed trailing branches under `All`, `Any`, and `Not` fail closed (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_prevalidates_malformed_trailing_branches_before_short_circuit() {
    let world = campaign_sandbox_world(105);

    assert!(
        !evaluate_condition(
            &world,
            &ConditionExpr::All {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 99 },
                    ConditionExpr::TurnAtLeast { turn: 1 },
                ],
            },
        )
        .expect("valid short-circuiting All must evaluate Ok(false)")
    );

    let invalid_date_leaf = ConditionExpr::DateAtLeast {
        year: 1939,
        month: 2,
        day: 29,
    };
    let unknown_nation_leaf = ConditionExpr::NationBelligerent {
        nation: major_nation("unknown_power"),
    };

    let cases = [
        (
            "All with false first branch and malformed unknown nation trailing branch",
            ConditionExpr::All {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 99 },
                    unknown_nation_leaf.clone(),
                ],
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "Any with true first branch and malformed unknown nation trailing branch",
            ConditionExpr::Any {
                conditions: vec![ConditionExpr::TurnAtLeast { turn: 1 }, unknown_nation_leaf],
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "All with false first branch and invalid Gregorian DateAtLeast trailing branch",
            ConditionExpr::All {
                conditions: vec![
                    ConditionExpr::TurnAtLeast { turn: 99 },
                    invalid_date_leaf.clone(),
                ],
            },
            CampaignErrorCode::InvalidCalendar,
        ),
        (
            "Not wrapping invalid Gregorian DateAtLeast",
            ConditionExpr::Not {
                condition: Box::new(invalid_date_leaf),
            },
            CampaignErrorCode::InvalidCalendar,
        ),
    ];

    for (label, condition, expected_code) in cases {
        let error = evaluate_condition(&world, &condition).expect_err(label);
        assert_eq!(error.code, expected_code, "{label}");
    }
}

/// Verifies [`evaluate_condition`] rejects empty combinators, unknown IDs, `TurnAtLeast { turn: 0 }`,
/// invalid flag keys, `threshold_bps > BPS_SCALE`, and invalid Gregorian `DateAtLeast` target
/// dates (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_rejects_malformed_ast_ids_bounds_keys_and_dates() {
    let world = campaign_sandbox_world(106);

    let leap_day_reached = evaluate_condition(
        &world,
        &ConditionExpr::DateAtLeast {
            year: 1940,
            month: 2,
            day: 29,
        },
    )
    .expect("valid leap day 1940-02-29 must evaluate cleanly");
    assert!(!leap_day_reached);

    let invalid_cases = [
        (
            "empty All combinator",
            ConditionExpr::All {
                conditions: Vec::new(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "empty Any combinator",
            ConditionExpr::Any {
                conditions: Vec::new(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "TurnAtLeast turn zero",
            ConditionExpr::TurnAtLeast { turn: 0 },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "HexControlledBy out-of-bounds hex",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(99, 99),
                side: slug("allies"),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "HexControlledBy unknown side",
            ConditionExpr::HexControlledBy {
                hex: HexCoord::new(0, 0),
                side: slug("unknown_side"),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "NationBelligerent unknown major",
            ConditionExpr::NationBelligerent {
                nation: major_nation("unknown_power"),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "NationCapitulated unknown minor",
            ConditionExpr::NationCapitulated {
                nation: minor_nation("unknown_minor"),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "DecisionFlagSet empty flag key",
            ConditionExpr::DecisionFlagSet {
                flag: String::new(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "DecisionFlagSet whitespace-only flag key",
            ConditionExpr::DecisionFlagSet {
                flag: "   ".to_owned(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "DecisionFlagSet Bidi override flag key",
            ConditionExpr::DecisionFlagSet {
                flag: "evil\u{202E}key".to_owned(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "DecisionFlagSet ZWNJ invisible flag key",
            ConditionExpr::DecisionFlagSet {
                flag: "evil\u{200C}key".to_owned(),
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "AlignmentAtLeast unknown minor",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("unknown_minor"),
                side: PlayableSide::Allies,
                threshold_bps: 5_000,
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "AlignmentAtLeast threshold above BPS_SCALE",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: sim_core::BPS_SCALE + 1,
            },
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "DateAtLeast month zero",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 0,
                day: 1,
            },
            CampaignErrorCode::InvalidCalendar,
        ),
        (
            "DateAtLeast month thirteen",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 13,
                day: 1,
            },
            CampaignErrorCode::InvalidCalendar,
        ),
        (
            "DateAtLeast day zero",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 9,
                day: 0,
            },
            CampaignErrorCode::InvalidCalendar,
        ),
        (
            "DateAtLeast Feb 29 in non-leap century 1900",
            ConditionExpr::DateAtLeast {
                year: 1900,
                month: 2,
                day: 29,
            },
            CampaignErrorCode::InvalidCalendar,
        ),
        (
            "DateAtLeast Apr 31",
            ConditionExpr::DateAtLeast {
                year: 1939,
                month: 4,
                day: 31,
            },
            CampaignErrorCode::InvalidCalendar,
        ),
    ];

    for (label, condition, expected_code) in invalid_cases {
        let error = evaluate_condition(&world, &condition).expect_err(label);
        assert_eq!(error.code, expected_code, "{label}");
    }
}

/// Verifies [`evaluate_condition`] accepts exact 1-based depth `MAX_CONDITION_DEPTH` (`8`) and
/// fails closed at depth `9` across `Not`, `All`, and `Any` nesting (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_enforces_one_based_max_condition_depth_ceiling_across_combinators() {
    let world = campaign_sandbox_world(107);
    let leaf = ConditionExpr::TurnAtLeast { turn: 1 };

    let depth_eight_cases = [
        (
            "Not nesting depth 8 (odd count inverts true -> false)",
            wrap_with_not(leaf.clone(), MAX_CONDITION_DEPTH - 1),
            false,
        ),
        (
            "All nesting depth 8 evaluates Ok(true)",
            wrap_with_all(leaf.clone(), MAX_CONDITION_DEPTH - 1),
            true,
        ),
        (
            "Any nesting depth 8 evaluates Ok(true)",
            wrap_with_any(leaf.clone(), MAX_CONDITION_DEPTH - 1),
            true,
        ),
    ];
    for (label, condition, expected) in depth_eight_cases {
        let evaluated = evaluate_condition(&world, &condition).expect(label);
        assert_eq!(evaluated, expected, "{label}");
    }

    let depth_nine_cases = [
        (
            "Not nesting depth 9 rejected",
            wrap_with_not(leaf.clone(), MAX_CONDITION_DEPTH),
        ),
        (
            "All nesting depth 9 rejected",
            wrap_with_all(leaf.clone(), MAX_CONDITION_DEPTH),
        ),
        (
            "Any nesting depth 9 rejected",
            wrap_with_any(leaf, MAX_CONDITION_DEPTH),
        ),
    ];
    for (label, condition) in depth_nine_cases {
        let error = evaluate_condition(&world, &condition).expect_err(label);
        assert_eq!(error.code, CampaignErrorCode::PreconditionFailed, "{label}");
    }
}
