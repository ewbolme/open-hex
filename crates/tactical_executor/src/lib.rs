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

//! Pure-Rust tactical execution layer, canonical Stage 2a delta / Stage 3 plan / `EngineTransport`
//! wire DTOs, bounded Fog-of-War pathfinding, and Cuts 1–7 native JSON-lines stdio host for
//! `open-hex` (`CINV-1`, `CINV-2`, `CINV-4`, `CINV-6`).

mod base64;
mod dto;
mod error;
mod executor;
mod host;
mod pathfinding;
mod protocol_abi;
mod stage2;
mod validation;

pub use base64::decode_openhex_base64;
pub use dto::{
    AirDirectivePlan, AirWingObjective, ApplyActionWireResult, DegradedObjectiveNote,
    DegradedObjectiveReason, EndTurnWireResult, EngineStateSummary, EngineTransportError,
    EngineTransportErrorCode, EngineTransportRequest, EngineTransportResponse, FallbackPolicyMode,
    GroundObjective, MatchSeedHex, NavalMissionPlan, NavalObjective, OperationalPlan,
    OperationalPosture, ScenarioLoadSource, Stage2aDeltaSummary, TacticalDomain,
    TacticalExecuteRequest, TacticalExecuteResponse, TacticalHaltCode, TacticalHaltError,
    TheaterPlanBundle,
};
pub use error::{TacticalError, TacticalErrorCode};
pub use executor::{DeterministicTacticalExecutor, TacticalExecutor};
pub use host::{EngineFactory, EngineTransportHost, GroundSliceEngineFactory, NoEngineFactory};
#[cfg(feature = "stdio-host")]
pub use host::{
    HostProgramMode, JsonLineAnswer, host_program_mode, run_json_lines_loop, run_stdio_host,
    write_abi_version,
};
pub use pathfinding::{SeaGoalMode, find_bounded_land_path, find_bounded_sea_path};
pub use protocol_abi::PROTOCOL_ABI_VERSION;
pub use stage2::compute_stage2a_delta_summary;
pub use validation::{ValidatedTheaterPlan, validate_theater_plan_bundle};

/// Minimum admissible land edge Movement Points cost guaranteeing land A* admissibility (`RSK-133`).
pub const MIN_LAND_STEP_COST: u16 = 1;
/// Hard hex-distance bound for goal-centered bounded strategic guidance (`RSK-059`).
pub const MAX_STRATEGIC_RADIUS_HEXES: u8 = 16;
/// Hard expanded-node ceiling per bounded strategic backward search (`RSK-018`, `RSK-059`).
pub const MAX_STRATEGIC_SEARCH_NODES: usize = 512;
/// Hard expanded-node ceiling (excluding stale pops) per forward land/sea A* search (`RSK-018`).
pub const MAX_FORWARD_ASTAR_NODES: usize = 2_048;
/// Per-plan cap on ground, air, or naval objective entries.
pub const MAX_PLAN_OBJECTIVES: usize = 128;
/// Per-objective cap on `GroundObjective::AdvanceAxis::waypoints`.
pub const MAX_WAYPOINTS_PER_OBJECTIVE: usize = 64;
/// Per-objective cap on `assigned_units` vectors in `GroundObjective`.
pub const MAX_ASSIGNED_UNITS_PER_OBJECTIVE: usize = 256;
/// Per-objective cap on `NavalObjective::AssembleFleet::ship_ids`.
pub const MAX_SHIPS_PER_FLEET: usize = 128;
/// UTF-8 byte ceiling on optional non-simulation `notes` metadata fields.
pub const MAX_PLAN_NOTES_BYTES: usize = 2_048;
/// Maximum single JSON-line request length accepted by `open-hex-stdio-host` (32 MiB).
pub const MAX_STDIO_LINE_BYTES: usize = 32 * 1024 * 1024;
/// Maximum decoded `.openhex` archive byte size (23 MiB).
pub const MAX_OPENHEX_BASE64_DECODED_BYTES: usize = 23 * 1024 * 1024;
