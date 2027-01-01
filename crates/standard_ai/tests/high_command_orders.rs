//! When a prior standing-order summary binds a theatre and when it is treated as absent
//! (design §2.4, goal G-6, invariant INV-7).

#![cfg(not(target_arch = "wasm32"))]

mod common;

use common::planning::{directives_for, planner_input};
use common::scenario::{
    INFANTRY, UK_MAIN, add_ground_unit, at, front_bundle, set_peace, slug, start,
};
use fog_of_war::FowView;
use standard_ai::tuning::HIGH_COMMAND_BINDING_ROUNDS;
use standard_ai::{
    PlannerInput, StandingOrderEntry, StandingOrderSource, StandingOrderSummary,
    TheaterDirectivePlan,
};
use tactical_executor::OperationalPosture;
use turn_engine::TurnEngine;

/// Round that the tests plan; it leaves room for summaries of earlier rounds.
const CURRENT_ROUND: u32 = 10;

/// Starts a game in which the situation alone would make `uk_main` attack Berlin with priority 1.
fn attacking_britain(at_peace: bool) -> TurnEngine {
    let mut bundle = front_bundle(16, 4);
    add_ground_unit(&mut bundle, "british", INFANTRY, UK_MAIN, at(12, 0));
    if at_peace {
        set_peace(&mut bundle);
    }
    start(bundle)
}

/// Copies the view of the active side and dates it to [`CURRENT_ROUND`].
fn view_in_current_round(engine: &TurnEngine) -> FowView {
    FowView {
        turn: CURRENT_ROUND,
        ..planner_input(engine).view.clone()
    }
}

/// Plans the directives in [`CURRENT_ROUND`] with the given prior summary.
fn plan_after(engine: &TurnEngine, prior: Option<&StandingOrderSummary>) -> TheaterDirectivePlan {
    let view = view_in_current_round(engine);
    directives_for(&PlannerInput {
        view: &view,
        prior_standing_orders: prior,
        ..planner_input(engine)
    })
}

/// Builds an order of High Command: `theater` defends with priority 4.
fn defend(theater: &str) -> StandingOrderEntry {
    StandingOrderEntry {
        theater_command_id: slug(theater),
        posture_guidance: OperationalPosture::Defensive,
        priority: 4,
        objectives_summary: "Hold the line.".to_owned(),
        constraints: vec!["No withdrawal.".to_owned()],
    }
}

/// Builds a High Command summary of the current round that makes `uk_main` defend.
fn binding_summary() -> StandingOrderSummary {
    StandingOrderSummary {
        side_id: slug("allies"),
        major_power_id: slug("uk"),
        turn: CURRENT_ROUND,
        source: StandingOrderSource::HighCommand,
        fallback_reason: None,
        national_intent: "Wait for the Americans.".to_owned(),
        theater_directives: vec![defend(UK_MAIN)],
    }
}

/// A binding order replaces posture and priority from its own round to the last round of the
/// window, and the summary says that it was carried forward.
#[test]
fn a_recent_high_command_order_binds_posture_and_priority() {
    let engine = attacking_britain(false);
    for age in [0, HIGH_COMMAND_BINDING_ROUNDS] {
        let prior = StandingOrderSummary {
            turn: CURRENT_ROUND - age,
            ..binding_summary()
        };

        let plan = plan_after(&engine, Some(&prior));

        let directive = &plan.theater_directives[0];
        assert_eq!(
            (directive.posture, directive.priority),
            (OperationalPosture::Defensive, 4),
            "age {age}"
        );
        assert_eq!(
            plan.standing_orders.source,
            StandingOrderSource::CarriedForward,
            "age {age}"
        );
    }
}

/// A foreign, stale or malformed summary changes nothing: the plan equals the one without it.
#[test]
fn a_summary_that_does_not_bind_is_treated_as_absent() {
    /// Spoils a summary that would otherwise bind.
    type Spoil = fn(&mut StandingOrderSummary);
    let cases: [(&str, Spoil); 10] = [
        ("fallback source", |prior| {
            prior.source = StandingOrderSource::FallbackSynthesized;
        }),
        ("carried-forward source", |prior| {
            prior.source = StandingOrderSource::CarriedForward;
        }),
        ("other power", |prior| {
            prior.major_power_id = slug("germany")
        }),
        ("unknown power", |prior| {
            prior.major_power_id = slug("atlantis")
        }),
        ("too old", |prior| {
            prior.turn = CURRENT_ROUND - HIGH_COMMAND_BINDING_ROUNDS - 1;
        }),
        ("from a later round", |prior| prior.turn = CURRENT_ROUND + 1),
        ("unknown theatre", |prior| {
            prior.theater_directives = vec![defend("nowhere")];
        }),
        ("priority below 1", |prior| {
            prior.theater_directives[0].priority = 0;
        }),
        ("priority above 5", |prior| {
            prior.theater_directives[0].priority = 6;
        }),
        ("entry beyond the first 32", |prior| {
            let mut entries = vec![defend("nowhere"); 32];
            entries.append(&mut prior.theater_directives);
            prior.theater_directives = entries;
        }),
    ];
    let engine = attacking_britain(false);
    let unbound_plan = plan_after(&engine, None);
    assert_eq!(
        unbound_plan.theater_directives[0].posture,
        OperationalPosture::Offensive
    );

    for (case, spoil) in cases {
        let mut prior = binding_summary();
        spoil(&mut prior);
        assert_eq!(plan_after(&engine, Some(&prior)), unbound_plan, "{case}");
    }
}

/// An ignored entry does not keep a sound entry of the same summary from binding.
#[test]
fn a_bad_entry_leaves_the_other_entries_in_force() {
    let engine = attacking_britain(false);
    let mut prior = binding_summary();
    prior.theater_directives.insert(0, defend("nowhere"));

    let plan = plan_after(&engine, Some(&prior));

    assert_eq!(
        plan.theater_directives[0].posture,
        OperationalPosture::Defensive
    );
}

/// Texts of the prior summary do not reach the new one, which is written afresh.
#[test]
fn texts_of_a_binding_summary_are_ignored() {
    let engine = attacking_britain(false);
    let mut shouting = binding_summary();
    shouting.national_intent = "x".repeat(100_000);
    shouting.theater_directives[0].objectives_summary = "y".repeat(100_000);

    assert_eq!(
        plan_after(&engine, Some(&shouting)),
        plan_after(&engine, Some(&binding_summary()))
    );
}

/// High Command cannot make a power at peace do anything but hold.
#[test]
fn a_power_at_peace_holds_under_any_order() {
    let engine = attacking_britain(true);
    let mut prior = binding_summary();
    prior.theater_directives[0].posture_guidance = OperationalPosture::Offensive;

    let plan = plan_after(&engine, Some(&prior));

    assert_eq!(plan.theater_directives[0].posture, OperationalPosture::Hold);
}
