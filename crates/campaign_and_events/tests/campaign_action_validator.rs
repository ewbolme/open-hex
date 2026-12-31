//! Integration tests for `CampaignActionValidator` direct trait guards and exact
//! `ValidationErrorCode` precedence (`MatchEnded -> NotActivePower -> DomainNotSupported ->
//! InvalidTarget -> RuleViolation -> NotOwnedByActivePower -> InsufficientResources`) with 1:1
//! `execute_campaign_action` parity (`G-2`, `INV-2`, `INV-3`).

mod common;

use campaign_and_events::{CampaignActionValidator, CampaignErrorCode, execute_campaign_action};
use common::{
    assert_campaign_action_rejected_atomically, campaign_sandbox_bundle, campaign_sandbox_world,
    major_nation, make_decision_event, minor_nation, safe_i64, set_power_available_ic, slug,
    with_checkpoint_override, world_with_uk_active,
};
use fog_of_war::{DomainActionValidator, FowSession, ValidationErrorCode, ValidationView};
use scenario_schema::EventEffect;
use sim_core::{
    CampaignAction, EconomyAction, GroundAction, HexCoord, NavalAirAction, PlayableSide, TurnAction,
};

/// Verifies direct `DomainActionValidator::validate` calls on [`CampaignActionValidator`] enforce
/// `MatchEnded -> NotActivePower -> DomainNotSupported` guard precedence across a table of views
/// and non-campaign actions (`G-2`, `INV-2`, `INV-3`).
#[test]
fn direct_validator_trait_enforces_guard_precedence_table() {
    let active_world = campaign_sandbox_world(201);
    let mut ended_world = active_world.clone();
    ended_world
        .set_victor(PlayableSide::Allies)
        .expect("set campaign victor");
    let mut capitulated_active_world = with_checkpoint_override(&active_world, |dynamic_state| {
        dynamic_state
            .diplomacy_weather
            .major_powers
            .get_mut("uk")
            .expect("uk power")
            .capitulated = true;
    });

    let active_session = FowSession::new(active_world.clone());
    let ended_session = FowSession::new(ended_world.clone());
    let capitulated_session = FowSession::new(capitulated_active_world.clone());

    let allies_view = active_session
        .fow_view(&slug("allies"))
        .expect("active allies view");
    let axis_view = active_session
        .fow_view(&slug("axis"))
        .expect("non-active axis view");
    let capitulated_allies_view = capitulated_session
        .fow_view(&slug("allies"))
        .expect("allies view with capitulated active UK");
    let ended_axis_view = ended_session
        .fow_view(&slug("axis"))
        .expect("post-victory axis view");

    let ground_action = TurnAction::Ground {
        action: GroundAction::EntrenchUnit {
            unit_id: slug("uk_infantry_1"),
        },
    };
    let economy_action = TurnAction::Economy {
        action: EconomyAction::RepairInfra {
            hex: HexCoord::new(0, 0),
            ic_spend: safe_i64(10),
        },
    };
    let naval_air_action = TurnAction::NavalAir {
        action: NavalAirAction::RebaseAirWing {
            air_wing_id: slug("uk_air_wing_1"),
            target_airfield_hex: HexCoord::new(0, 2),
        },
    };
    let valid_campaign_action = TurnAction::Campaign {
        action: CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    };

    let cases = [
        (
            "active view rejects Ground action with DomainNotSupported",
            &allies_view,
            active_world.static_scenario(),
            &ground_action,
            ValidationErrorCode::DomainNotSupported,
        ),
        (
            "active view rejects Economy action with DomainNotSupported",
            &allies_view,
            active_world.static_scenario(),
            &economy_action,
            ValidationErrorCode::DomainNotSupported,
        ),
        (
            "active view rejects NavalAir action with DomainNotSupported",
            &allies_view,
            active_world.static_scenario(),
            &naval_air_action,
            ValidationErrorCode::DomainNotSupported,
        ),
        (
            "non-active viewing side returns NotActivePower ahead of DomainNotSupported",
            &axis_view,
            active_world.static_scenario(),
            &ground_action,
            ValidationErrorCode::NotActivePower,
        ),
        (
            "capitulated active power returns NotActivePower",
            &capitulated_allies_view,
            capitulated_active_world.static_scenario(),
            &valid_campaign_action,
            ValidationErrorCode::NotActivePower,
        ),
        (
            "declared victor returns MatchEnded ahead of NotActivePower and DomainNotSupported",
            &ended_axis_view,
            ended_world.static_scenario(),
            &ground_action,
            ValidationErrorCode::MatchEnded,
        ),
    ];

    for (label, fow_view, scenario, action, expected_code) in cases {
        let error = CampaignActionValidator
            .validate(&ValidationView::from_fow_view(fow_view), scenario, action)
            .expect_err(label);
        assert_eq!(error.code(), expected_code, "{label}");
    }

    let executor_error = execute_campaign_action(
        &mut capitulated_active_world,
        &CampaignAction::DeclareWar {
            target: minor_nation("norway"),
        },
    )
    .expect_err("capitulated active power must fail execution with InactivePower");
    assert_eq!(executor_error.code, CampaignErrorCode::InactivePower);
}

/// Verifies exact `ValidationErrorCode` precedence (`MatchEnded -> InvalidTarget -> RuleViolation
/// -> NotOwnedByActivePower -> InsufficientResources`) using genuine compound violations and 1:1
/// `execute_campaign_action` parity with zero mutation (`G-2`, `INV-3`).
#[test]
fn campaign_action_validator_and_executor_enforce_error_precedence_table() {
    let mut bundle = campaign_sandbox_bundle();
    bundle.events.events.insert(
        slug("ev_usa_prompt"),
        make_decision_event(
            "usa",
            "opt_accept",
            vec![EventEffect::SetDecisionFlag {
                flag: "usa_accepted".to_owned(),
                value: true,
            }],
        ),
    );
    let mut world = world_with_uk_active(bundle, 202);
    set_power_available_ic(&mut world, "uk", 5);
    world
        .set_pending_decision(slug("ev_usa_prompt"), slug("usa"))
        .expect("register USA pending decision");

    let cases = [
        (
            "InvalidTarget unknown minor beats InsufficientResources (500 > 5 IC)",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("unknown_minor"),
                ic_spend: safe_i64(500),
            },
            ValidationErrorCode::InvalidTarget,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "RuleViolation already-aligned minor beats InsufficientResources (500 > 5 IC)",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("canada"),
                ic_spend: safe_i64(500),
            },
            ValidationErrorCode::RuleViolation,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "NotOwnedByActivePower on active same-side USA pending decision",
            CampaignAction::RespondDecision {
                event_id: slug("ev_usa_prompt"),
                option_id: slug("opt_accept"),
            },
            ValidationErrorCode::NotOwnedByActivePower,
            CampaignErrorCode::PreconditionFailed,
        ),
        (
            "InsufficientResources when IC spend exceeds available_ic on valid neutral minor",
            CampaignAction::InfluenceMinor {
                minor_nation_id: slug("norway"),
                ic_spend: safe_i64(10),
            },
            ValidationErrorCode::InsufficientResources,
            CampaignErrorCode::PreconditionFailed,
        ),
    ];

    for (label, action, expected_validation, expected_campaign) in cases {
        assert_campaign_action_rejected_atomically(
            &mut world,
            &action,
            expected_validation,
            expected_campaign,
            label,
        );
    }

    world
        .set_victor(PlayableSide::Axis)
        .expect("declare victor");
    assert_campaign_action_rejected_atomically(
        &mut world,
        &CampaignAction::DeclareWar {
            target: major_nation("unknown_power"),
        },
        ValidationErrorCode::MatchEnded,
        CampaignErrorCode::MatchEnded,
        "MatchEnded beats InvalidTarget",
    );
}
