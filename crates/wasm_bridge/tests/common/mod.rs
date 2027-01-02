//! Helpers shared by the tests of `wasm_bridge`: calls of the dispatch core with JSON in and out,
//! save files taken apart and put together, and the scenarios of the earlier crates' own tests.

// Each test binary compiles this module and uses only a part of it.
#![allow(dead_code)]

pub mod bridge;
pub mod orders;
pub mod save_files;
pub mod sessions;
pub mod staff;

/// Unit types of the small scenarios in [`scenario`].
#[path = "../../../standard_ai/tests/common/catalog.rs"]
pub mod catalog;
/// The planners called natively, for the answers that the bridge must give.
#[path = "../../../standard_ai/tests/common/planning.rs"]
pub mod planning;
/// Scenarios with the staff and forces that the Standard AI needs.
#[path = "../../../standard_ai/tests/common/scenario.rs"]
pub mod scenario;
/// Standing orders of a High Command that bind a theater.
#[path = "../../../standard_ai/tests/common/standing_orders.rs"]
pub mod standing_orders;

/// Archives and theater plan requests of `tactical_executor`'s tests.
#[path = "../../../tactical_executor/tests/common/mod.rs"]
pub mod executor_fixtures;
/// Scenarios, save containers and damaged sessions of `match_protocol`'s tests.
#[path = "../../../match_protocol/tests/common/mod.rs"]
pub mod protocol_fixtures;
