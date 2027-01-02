//! The play-side module of `open-hex`: one scenario, one live match and one replay behind a small
//! set of calls that take and return JSON text and bytes.
//!
//! [`BridgeCore`] holds every rule and has no JavaScript type in it; `WasmBridgeExports`, compiled
//! for `wasm32` only, hands its answers to JavaScript.

mod bridge_core;
mod bridge_error;
#[cfg(target_arch = "wasm32")]
mod exports;

pub use bridge_core::BridgeCore;
pub use bridge_error::BridgeError;
#[cfg(target_arch = "wasm32")]
pub use exports::{CallOutcome, WasmBridgeExports};
