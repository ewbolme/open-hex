//! Helpers shared by the tests of `standard_ai`: small scenarios as plain data, calls of the
//! planners, checks on match records, an engine wrapper that records and fails calls, and runs of the
//! command-line tool.

// Each test binary compiles this module and uses only a part of it.
#![allow(dead_code)]

pub mod catalog;
pub mod match_summaries;
pub mod planning;
pub mod scenario;
pub mod standing_orders;
#[cfg(all(feature = "cli", not(target_arch = "wasm32")))]
pub mod tool;
pub mod watched_engine;
