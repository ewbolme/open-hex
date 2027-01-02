//! Crate-internal tests of states that no request to [`crate::BridgeCore`] can bring about, with
//! the scenarios and the archive writer of the earlier crates' own tests.

mod fallback_planner_failures;

/// Unit types of the small scenarios in [`scenario`].
#[allow(dead_code)]
#[path = "../../../standard_ai/tests/common/catalog.rs"]
mod catalog;
/// Archives of `tactical_executor`'s tests.
#[path = "../../../tactical_executor/tests/common/mod.rs"]
mod executor_fixtures;
/// Scenarios with the staff and forces that the Standard AI needs.
#[allow(dead_code)]
#[path = "../../../standard_ai/tests/common/scenario.rs"]
mod scenario;
