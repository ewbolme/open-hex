#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Rule-based computer player of Open-Hex and the runner of whole AI-versus-AI games.
//!
//! The crate has three layers: planners, which are pure functions from a side's
//! [`fog_of_war::FowView`] to proposed actions and theatre plans; the turn player
//! [`play_power_turn`], which plays the active power's turn through any
//! [`fog_of_war::SimulationEngine`]; and the match runner [`run_match`].
//!
//! The parallel batch and the command-line tool are native only. Everything else also runs on
//! `wasm32`.

#[cfg(not(target_arch = "wasm32"))]
mod batch;
#[cfg(all(feature = "cli", not(target_arch = "wasm32")))]
pub mod cli;
mod directives;
mod error;
mod failure;
mod match_runner;
mod match_summary;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod pack_job;
mod planner_input;
mod situation;
mod standing_orders;
mod strategic;
mod theater;
pub mod tuning;
mod turn_player;

#[cfg(not(target_arch = "wasm32"))]
pub use batch::{MatchTimings, TimedMatch, run_batch, run_batch_timed};
pub use directives::{TheaterDirective, TheaterDirectivePlan, plan_theater_directives};
pub use error::{StandardAiError, StandardAiErrorCode};
pub use match_runner::{MatchJob, MatchOptions, run_match};
pub use match_summary::{
    CapitulationRecord, MatchOutcome, MatchSummary, PowerActivity, RoundDigest,
};
pub use planner_input::PlannerInput;

/// Number of this version of the AI's rules.
///
/// Every commit that changes how the AI decides raises it by one, so that the gym can tell two
/// versions apart. Version 1 is the first implementation.
pub const AI_VERSION: u32 = 1;

pub use standing_orders::{StandingOrderEntry, StandingOrderSource, StandingOrderSummary};
pub use strategic::{StrategicTurnPlan, plan_strategic_turn};
pub use theater::{TheaterOrders, plan_theater};
pub use turn_player::{PowerTurnReport, TurnOptions, play_power_turn};
