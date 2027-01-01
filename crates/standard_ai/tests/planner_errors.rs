//! Errors of the three planners for a wrong power or theatre (design §2.2.1 and §2.5,
//! `StandardAiError`).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{directive, planner_input};
use common::scenario::{GERMANY_MAIN, UK_MAIN, front_bundle, slug, start};
use sim_core::MajorPowerId;
use standard_ai::{
    PlannerInput, StandardAiError, StandardAiErrorCode, plan_strategic_turn, plan_theater,
    plan_theater_directives,
};
use tactical_executor::OperationalPosture;

/// Checks that a planner refused its input with `code` and left the turn player's fields empty.
fn assert_planner_error(error: &StandardAiError, code: StandardAiErrorCode) {
    assert_eq!(error.code, code, "{error}");
    assert!(error.steps_applied.is_empty());
    assert_eq!(error.stage_on_return, None);
}

/// No planner plans for Germany while Britain is the active power of the view.
#[test]
fn planners_refuse_a_power_that_is_not_active() {
    let engine = start(front_bundle(12, 3));
    let germany: MajorPowerId = slug("germany");
    let input = PlannerInput {
        major_power_id: &germany,
        ..planner_input(&engine)
    };
    let hold = directive(GERMANY_MAIN, OperationalPosture::Hold);

    let errors = [
        plan_strategic_turn(&input).expect_err("strategic planner"),
        plan_theater_directives(&input).expect_err("directive planner"),
        plan_theater(&input, &hold, None).expect_err("theatre planner"),
    ];

    for error in &errors {
        assert_planner_error(error, StandardAiErrorCode::NotActivePower);
    }
}

/// A directive must name a theatre of the planned power: not an unknown node, a theatre of
/// another power or the high command.
#[test]
fn theatre_planner_refuses_a_node_that_is_no_own_theatre() {
    let engine = start(front_bundle(12, 3));
    let input = planner_input(&engine);

    for node in ["nowhere", GERMANY_MAIN, "uk_high_command"] {
        let mut order = directive(UK_MAIN, OperationalPosture::Hold);
        order.theater_command_id = slug(node);
        let error = plan_theater(&input, &order, None).expect_err(node);
        assert_planner_error(&error, StandardAiErrorCode::UnknownTheater);
    }
}
