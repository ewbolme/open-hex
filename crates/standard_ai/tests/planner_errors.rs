//! Errors of the three planners for a wrong power or theatre, and of the strategic planner for a view
//! that lacks something (design §2.2.1 and §2.5, `StandardAiError`).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{directive, planner_input};
use common::scenario::{
    GERMANY_MAIN, UK_MAIN, at, front_bundle, front_with_units, major_nation, slug, start,
};
use fog_of_war::{FowView, ProductionQueueItemView};
use sim_core::{MajorPowerId, SafeI64};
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

/// Change after which a view does not fit its scenario any more.
type ViewDamage = fn(&mut FowView);

/// Takes the economy of Britain out of `view`.
fn remove_british_stockpile(view: &mut FowView) {
    let stockpile = view.economy.stockpiles.remove("uk");
    assert!(stockpile.is_some(), "fixture: Britain has an economy");
}

/// Gives `unit_0` in `view` a type that the scenario does not define.
fn make_unit_type_unknown(view: &mut FowView) {
    let unit = view.friendly_ground_units.get_mut("unit_0");
    unit.expect("fixture: the unit is in the view").unit_type_id = slug("unheard_of");
}

/// Puts an item of a type that the scenario does not define into the British production queue.
fn queue_unknown_unit_type(view: &mut FowView) {
    let one_point = SafeI64::new(1).expect("fixture: a small number");
    let item = ProductionQueueItemView {
        unit_type_id: slug("unheard_of"),
        target_hex: at(0, 0),
        command_node_id: slug(UK_MAIN),
        owner_nation: major_nation("uk"),
        remaining_ic: one_point,
        total_ic: one_point,
    };
    let queues = &mut view.economy.production_queue;
    queues.entry(slug("uk")).or_default().push(item);
}

/// A view without the economy of the active power, with a unit of an unknown type or with an item of
/// an unknown type in the production queue is an engine fault. No engine gives such a view, so it is
/// changed.
#[test]
fn strategic_planner_reports_an_incomplete_view_as_an_engine_fault() {
    let engine = start(front_with_units(&[(2, 1)]));
    let cases: [(&str, ViewDamage); 3] = [
        ("no economy", remove_british_stockpile),
        ("unknown unit type", make_unit_type_unknown),
        (
            "unknown unit type in the production queue",
            queue_unknown_unit_type,
        ),
    ];
    for (case, damage) in cases {
        let mut view = planner_input(&engine).view.clone();
        damage(&mut view);
        let input = PlannerInput {
            view: &view,
            ..planner_input(&engine)
        };

        let error = plan_strategic_turn(&input).expect_err(case);

        assert_planner_error(&error, StandardAiErrorCode::EngineFault);
    }
}
