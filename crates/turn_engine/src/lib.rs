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

//! Pure-Rust authoritative turn-phase orchestrator and action-only replay runner composing
//! `sim_core`, `fog_of_war`, and all four simulation domain crates (`ground_and_supply`,
//! `economy_and_production`, `campaign_and_events`, and `naval_and_air_ops`) into a unified
//! [`TurnEngine`] implementing [`fog_of_war::SimulationEngine`] (`CINV-1`, `CINV-2`, `CINV-4`,
//! `CINV-6`, `CINV-8`).

mod engine;
mod error;
mod lifecycle;
mod reconciliation;
mod replay;
#[cfg(test)]
mod unit_tests;

pub use engine::TurnEngine;
pub use error::{ReplayError, ReplayStepError, TurnEngineError, TurnEngineErrorCode};
pub use replay::{ReplayOutcome, ReplayStep, replay_from_static_scenario, replay_steps};

#[cfg(test)]
pub(crate) use lifecycle::has_epoch_headroom;
#[cfg(test)]
pub(crate) use reconciliation::{
    execute_attack_hex_fenced, execute_attack_hex_step, precheck_attack_hex_inputs,
    reconcile_captured_facilities,
};
