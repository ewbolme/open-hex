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

//! One Open-Hex host that holds a scenario, a live match and a replay, for a browser and for Node.
//!
//! [`BridgeCore`] is the whole dispatch logic as plain Rust: requests and results are JSON text or
//! bytes, and a failure is a [`BridgeError`] value. On `wasm32` the export layer wraps it for
//! `wasm-bindgen`; the feature `match-host` adds the native program that serves the same envelope
//! over standard input and output.

mod bridge_core;
mod bridge_error;
pub mod dto;
mod envelope;
#[cfg(target_arch = "wasm32")]
mod exports;
mod fallback_planners;
mod fallback_plans;
#[cfg(feature = "match-host")]
mod match_host;
mod match_methods;
mod match_slot;
mod reference_data;
mod render_data;
mod replay_slot;
mod request_json;
mod save_file;
mod save_methods;
mod scenario_methods;
mod scenario_slot;
mod staff_records;
mod standard_ai_turn;
mod step_effects;
mod turn_bundles;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod unit_tests;

pub use bridge_core::BridgeCore;
pub use bridge_error::BridgeError;
#[cfg(target_arch = "wasm32")]
pub use exports::{CallOutcome, WasmBridgeExports};
#[cfg(feature = "match-host")]
pub use match_host::run_match_host;
