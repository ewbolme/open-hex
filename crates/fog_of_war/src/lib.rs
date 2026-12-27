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

//! Pure-Rust Fog-of-War visibility derivation, strict allowlist wire projections, lazy per-side
//! revision tracking, zero-clone read-only action validation, and reusable session coordination
//! for `open-hex` (`CINV-1`, `CINV-2`, `CINV-4`, `CINV-8`).

mod digest;
mod dto;
mod error;
mod events;
#[cfg(test)]
mod overflow_tests;
mod projection;
mod session;
#[cfg(feature = "testkit")]
pub mod testkit;
mod tracker;
mod validation;
mod visibility;

pub use dto::{
    ActiveAirDirectiveView, CombatDomain, CombatParticipantRef, CombatReport, CombatReportLog,
    CombatSupportView, DetailedAirWingView, DetailedGroundUnitView, DetailedPortShipView,
    DetailedShipView, DetailedTaskForceView, FieldHqView, FilteredDomainEvent, FixedAttachmentView,
    FowDiplomacyView, FowEconomyView, FowHexView, FowView, GroundUnitLocationView,
    MajorPowerPublicView, MinorNationPublicView, ObserverView, PowerEconomyView,
    ProductionQueueItemView, RawCombatParticipant, RawCombatReport, RenderCommandLinkView,
    RenderConvoyRouteView, RenderHexTile, RenderSlice, RenderSliceChunk, SpottedAirWingView,
    SpottedFieldHqView, SpottedGroundUnitView, SpottedPortShipView, SpottedShipSummaryView,
    SpottedTaskForceView, Stage2ValidationView, TheaterFowSlice, TurnEventEntry, TurnEventLog,
};
pub use error::{ApplyActionError, FowError, FowErrorCode, ValidationError, ValidationErrorCode};
pub use session::{
    AnnotatedDomainEvent, ApplyActionResult, EndTurnResult, EventAttribution, FowSession,
    SimulationEngine,
};
pub use sim_core::{CommandNodeState, CommandableEntityRef};
pub use tracker::{FowTracker, ReplayObserverSession};
pub use validation::{
    CompositeActionValidator, DomainActionValidator, TurnExecutionStage, ValidationView,
    is_stage2_permitted_action, validate_live_action, validate_stage2_action,
};
pub use visibility::{
    HexVisibility, SideVisibility, apply_recon_sweep, apply_recon_sweep_radius,
    clear_side_transient_reveals, derive_side_visibility, is_last_active_power_on_side,
};

/// Persistent sensor radius of owned land hexes containing a city, victory points, port, airfield,
/// or supply depot.
pub const FACILITY_SENSOR_RANGE: u8 = 1;
/// Persistent sensor radius of an on-map `FieldHq`.
pub const FIELD_HQ_SENSOR_RANGE: u8 = 1;
/// Persistent sensor radius of an active `FixedAttachmentState`.
pub const FIXED_ATTACHMENT_SENSOR_RANGE: u8 = 1;
/// Default margin added to subtree anchor sensor ranges when deriving `TheaterFowSlice` dynamic AO.
pub const DEFAULT_THEATER_AO_MARGIN_HEXES: u8 = 4;
/// Hard ceiling on per-anchor radius during `TheaterFowSlice` AO derivation.
pub const MAX_THEATER_AO_RADIUS: u8 = 16;
/// Per-side, per-turn drop-newest cap on buffered `TurnEventLog` entries (`RSK-076`).
pub const MAX_TURN_EVENT_LOG_ENTRIES: usize = 4_096;
/// Per-side, per-turn drop-newest cap on buffered `CombatReportLog` entries (`RSK-076`).
pub const MAX_COMBAT_REPORTS_PER_TURN: usize = 1_024;
