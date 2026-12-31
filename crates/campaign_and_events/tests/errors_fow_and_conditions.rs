//! Integration tests for `From<CampaignError> for FowError`, `annotate_campaign_events` across
//! `FowSession::{execute_action, mutate_world, complete_turn}`, and `evaluate_condition` across
//! all 10 `ConditionExpr` variants, full-AST pre-validation, invalid dates, and `MAX_CONDITION_DEPTH`
//! (`G-1`, `G-4`, `INV-1`, `INV-2`).

mod common;

use campaign_and_events::{
    CampaignActionValidator, CampaignError, CampaignErrorCode, MAX_CONDITION_DEPTH,
    annotate_campaign_events, evaluate_campaign_events, evaluate_condition, evaluate_victory,
    execute_campaign_action,
};
use common::{
    campaign_sandbox_bundle, campaign_sandbox_world, composite_with_campaign, major_nation,
    minor_nation, sandbox_hex_id, slug, world_with_uk_active,
};
use fog_of_war::{FilteredDomainEvent, FowError, FowErrorCode, FowSession};
use scenario_schema::{DeclarativeEventDef, EventEffect};
use sim_core::{
    CampaignAction, ConditionExpr, DomainEvent, HexCoord, InitialAlignment, PlayableSide,
    TurnAction,
};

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

/// Verifies `From<CampaignError> for FowError` maps every `CampaignErrorCode` to its normative
/// `FowErrorCode` and preserves the static message template (`G-1`, `INV-2`).
#[test]
fn from_campaign_error_maps_all_codes_and_preserves_static_messages() {
    let cases = [
        (
            CampaignErrorCode::MatchEnded,
            "match ended message",
            FowErrorCode::MatchEnded,
        ),
        (
            CampaignErrorCode::InactivePower,
            "inactive power message",
            FowErrorCode::InactiveSide,
        ),
        (
            CampaignErrorCode::PreconditionFailed,
            "precondition failed message",
            FowErrorCode::SimCoreError,
        ),
        (
            CampaignErrorCode::InvalidCalendar,
            "invalid calendar message",
            FowErrorCode::SimCoreError,
        ),
        (
            CampaignErrorCode::IntegerOverflow,
            "integer overflow message",
            FowErrorCode::IntegerOverflow,
        ),
        (
            CampaignErrorCode::SimCoreError,
            "sim core error message",
            FowErrorCode::SimCoreError,
        ),
    ];

    for (campaign_code, expected_message, expected_fow_code) in cases {
        let converted: FowError = CampaignError::new(campaign_code, expected_message).into();
        assert_eq!(converted.code, expected_fow_code, "{campaign_code:?}");
        assert_eq!(converted.message, expected_message, "{campaign_code:?}");
    }
}

/// Verifies `annotate_campaign_events` produces empty `EventAttribution` across all 6 Cut 9
/// `DomainEvent` variants and integrates cleanly with `FowSession::{execute_action, mutate_world,
/// complete_turn}`, eagerly redacting `MinorAligned`/`MinorSpawned.command_node_id` for non-owning
/// sides (`G-1`, `INV-2`).
#[test]
fn annotate_campaign_events_redacts_minor_command_nodes_across_fow_session_lifecycle() {
    let sample_events = vec![
        DomainEvent::WarEntered {
            nation: major_nation("usa"),
            side_id: slug("allies"),
        },
        DomainEvent::MinorAligned {
            minor_nation_id: slug("norway"),
            controlling_major_power: slug("germany"),
            command_node_id: slug("minor_theater_norway"),
        },
        DomainEvent::MinorSpawned {
            minor_nation_id: slug("poland"),
            controlling_major_power: slug("uk"),
            command_node_id: slug("minor_theater_poland"),
        },
        DomainEvent::HexCaptured {
            hex: HexCoord::new(11, 5),
            old_owner: None,
            new_owner: minor_nation("poland"),
            has_port: false,
            has_airfield: false,
        },
        DomainEvent::NationCapitulated {
            nation: minor_nation("belgium"),
            victor_side: PlayableSide::Axis,
        },
        DomainEvent::VictoryTriggered {
            winner: PlayableSide::Allies,
        },
    ];
    let annotated = annotate_campaign_events(&sample_events);
    assert_eq!(annotated.len(), sample_events.len());
    for (entry, expected_event) in annotated.iter().zip(&sample_events) {
        assert_eq!(&entry.event, expected_event);
        assert_eq!(entry.attribution.former_facility_owner_side, None);
        assert_eq!(entry.attribution.moving_entity_side, None);
        assert_eq!(entry.attribution.contacted_entity_side, None);
    }

    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_spawn_poland"),
        DeclarativeEventDef {
            one_shot: true,
            condition: ConditionExpr::TurnAtLeast { turn: 1 },
            decision_prompt: None,
            effects: vec![EventEffect::SpawnMinorNation {
                minor_nation: slug("poland"),
                controlling_major_power: slug("uk"),
            }],
        },
    );
    let world = world_with_uk_active(bundle, 101);
    let mut session = FowSession::new(world);
    let validator = composite_with_campaign();

    // 1. `execute_action`: UK declares war on neutral Norway -> Norway aligns under Axis Germany.
    let declare_action = CampaignAction::DeclareWar {
        target: minor_nation("norway"),
    };
    let apply_result = session
        .execute_action(
            &validator,
            &TurnAction::Campaign {
                action: declare_action.clone(),
            },
            |authoritative_world| {
                let outcome = execute_campaign_action(authoritative_world, &declare_action)?;
                Ok((annotate_campaign_events(&outcome.events), Vec::new()))
            },
        )
        .expect("FowSession::execute_action must accept DeclareWar on neutral Norway");

    assert!(apply_result.events.iter().any(|filtered| matches!(
        filtered,
        FilteredDomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: None,
        } if minor_nation_id == &slug("norway") && controlling_major_power == &slug("germany")
    )));
    let axis_log_after_war = session
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    assert!(axis_log_after_war.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorAligned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: Some(node_id),
        } if minor_nation_id == &slug("norway")
            && controlling_major_power == &slug("germany")
            && node_id == &slug("minor_theater_norway")
    )));

    // 2. `mutate_world`: evaluate_campaign_events spawns Poland under Allies UK.
    let events_report = session
        .mutate_world(|authoritative_world| {
            let report = evaluate_campaign_events(authoritative_world)?;
            let annotated_events = annotate_campaign_events(&report.events);
            Ok((report, annotated_events, Vec::new()))
        })
        .expect("FowSession::mutate_world must evaluate campaign events");
    assert_eq!(
        events_report.triggered_events,
        vec![slug("ev_spawn_poland")]
    );

    let allies_log = session
        .turn_event_log(&slug("allies"))
        .expect("allies turn event log");
    assert!(allies_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorSpawned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: Some(node_id),
        } if minor_nation_id == &slug("poland")
            && controlling_major_power == &slug("uk")
            && node_id == &slug("minor_theater_poland")
    )));
    let axis_log = session
        .turn_event_log(&slug("axis"))
        .expect("axis turn event log");
    assert!(axis_log.entries.iter().any(|entry| matches!(
        &entry.event,
        FilteredDomainEvent::MinorSpawned {
            minor_nation_id,
            controlling_major_power,
            command_node_id: None,
        } if minor_nation_id == &slug("poland") && controlling_major_power == &slug("uk")
    )));

    // 3. `complete_turn`: advance turn and emit annotated VictoryTriggered event into snapshot.
    let end_turn_result = session
        .complete_turn(|authoritative_world| {
            authoritative_world
                .advance_turn(1, PlayableSide::Allies, slug("usa"))
                .expect("advance from uk to usa");
            let victory_outcome = evaluate_victory(authoritative_world, false)?;
            Ok((
                annotate_campaign_events(&victory_outcome.events),
                Vec::new(),
            ))
        })
        .expect("FowSession::complete_turn must succeed");
    assert_eq!(end_turn_result.completed_power, slug("uk"));
    assert!(!end_turn_result.turn_event_log.entries.is_empty());

    // Sanity check: CampaignActionValidator type is directly usable without CompositeActionValidator.
    let _direct_validator = CampaignActionValidator;
}

/// Verifies [`evaluate_condition`] across all 10 `ConditionExpr` variants for both true and false
/// outcomes, including `DateAtLeast`, sea-hex `HexControlledBy == Ok(false)`, capitulated hex
/// owners, and `AlignmentAtLeast` edge cases (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_evaluates_all_ten_variants_across_true_and_false_states() {
    let mut world = campaign_sandbox_world(102);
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
            "AlignmentAtLeast unaligned Norway at exact Allies 2_500",
            ConditionExpr::AlignmentAtLeast {
                minor_nation: slug("norway"),
                side: PlayableSide::Allies,
                threshold_bps: 2_500,
            },
            true,
        ),
        (
            "AlignmentAtLeast unaligned Norway below 2_501",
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
            "Not negation inverts false child to true",
            ConditionExpr::Not {
                condition: Box::new(ConditionExpr::NationBelligerent {
                    nation: major_nation("usa"),
                }),
            },
            true,
        ),
    ];

    for (label, condition, expected_result) in cases {
        let actual_result = evaluate_condition(&world, &condition).expect(label);
        assert_eq!(actual_result, expected_result, "{label}");
    }

    // Verify neutral minor with `alignment: None` still satisfies threshold_bps == 0 and fails >= 1.
    world
        .set_minor_alignment(
            &slug("norway"),
            Some(InitialAlignment {
                side: PlayableSide::Allies,
                bps: 0,
            }),
        )
        .expect("normalize Norway alignment to None");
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
    let world = campaign_sandbox_world(103);

    // Confirm valid baseline conjunctions succeed before testing malformed trailing branches.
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
    let world = campaign_sandbox_world(104);

    // Confirm valid leap-year target date evaluates cleanly.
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
/// fails closed at depth `MAX_CONDITION_DEPTH + 1` (`9`) (`G-4`, `INV-1`).
#[test]
fn evaluate_condition_enforces_one_based_max_condition_depth_ceiling() {
    let world = campaign_sandbox_world(105);
    assert_eq!(MAX_CONDITION_DEPTH, 8);

    // 7 `Not` wrappers + 1 leaf = 1-based depth 8 (odd number of Nots inverts `true` -> `false`).
    let exact_depth_eight = wrap_with_not(
        ConditionExpr::TurnAtLeast { turn: 1 },
        MAX_CONDITION_DEPTH - 1,
    );
    let evaluated = evaluate_condition(&world, &exact_depth_eight)
        .expect("depth equal to MAX_CONDITION_DEPTH (8) must succeed");
    assert!(!evaluated);

    // 8 `Not` wrappers + 1 leaf = 1-based depth 9 -> fails closed.
    let depth_nine = wrap_with_not(ConditionExpr::TurnAtLeast { turn: 1 }, MAX_CONDITION_DEPTH);
    let overflow_error = evaluate_condition(&world, &depth_nine)
        .expect_err("depth MAX_CONDITION_DEPTH + 1 (9) must fail closed");
    assert_eq!(overflow_error.code, CampaignErrorCode::PreconditionFailed);
}
