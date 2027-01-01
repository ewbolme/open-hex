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

//! Development harness of the scenario pack `scenarios/europe_atlantic`: the readable source of
//! its map, the derivation of `data/map.json`, the checks that `scenario_schema` does not make, and
//! a game of the Standard AI on the pack. It is never part of the pack.
//!
//! Only [`recorded`] is available on `wasm32`; everything else is native only.

#[cfg(not(target_arch = "wasm32"))]
pub mod ai_game;
#[cfg(not(target_arch = "wasm32"))]
mod authoring_checks;
#[cfg(not(target_arch = "wasm32"))]
mod calendar_sweep;
#[cfg(not(target_arch = "wasm32"))]
mod hex_label;
#[cfg(not(target_arch = "wasm32"))]
mod loaded_pack;
#[cfg(not(target_arch = "wasm32"))]
mod map_derivation;
#[cfg(not(target_arch = "wasm32"))]
mod map_frame;
#[cfg(not(target_arch = "wasm32"))]
mod map_source;
#[cfg(not(target_arch = "wasm32"))]
mod nation_identifier;
#[cfg(not(target_arch = "wasm32"))]
mod projection;
pub mod recorded;
#[cfg(not(target_arch = "wasm32"))]
mod regenerate_map;
#[cfg(not(target_arch = "wasm32"))]
mod release_lists;
#[cfg(not(target_arch = "wasm32"))]
mod start_position;
#[cfg(not(target_arch = "wasm32"))]
mod world_setup;

#[cfg(not(target_arch = "wasm32"))]
pub use self::{
    authoring_checks::{AuthoringCheck, AuthoringFailure, run_authoring_check},
    calendar_sweep::{CalendarSweepError, CalendarSweepReport, FiredEvent, run_calendar_sweep},
    loaded_pack::{LoadedPack, PackLoadError, pack_directory},
    map_derivation::{MapDerivationError, derive_map_json},
    map_source::{MalformedSource, MapSource, MapSourceText, ReferencePlace, SourceTable},
    projection::{GridPosition, american_block_position, project},
    regenerate_map::{RegenerateMapError, regenerate_map, run_regenerate_map},
    release_lists::{HarnessLists, HistoryEvent},
    start_position::{
        StartPositionError, StartPositionReport, SupplyReport, UnitsInSupply, check_start_position,
    },
};
