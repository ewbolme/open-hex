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

//! Pure-Rust deterministic diplomacy actions, pair-wise war-entry propagation, runtime minor
//! nation alignment and mid-game spawning, declarative boolean-AST campaign events, pending
//! decision timeout resolution, nation capitulation cleanup, and victory evaluation for
//! `open-hex` (`CINV-1`, `CINV-2`, `CINV-4`, `CINV-6`).
//!
//! # Caller Orchestration & Routing Obligations (`turn_engine`)
//!
//! - **Same-closure reconciliation:** Whenever [`execute_campaign_action`],
//!   [`evaluate_campaign_events`], [`resolve_expired_pending_decisions`], or
//!   [`evaluate_capitulations`] emits `DomainEvent::HexCaptured` or
//!   `DomainEvent::NationCapitulated`, the orchestrator must invoke facility reconciliation
//!   (`reconcile_captured_facility`, reading each captured hex's live post-pass owner when
//!   multiple effects touch the same hex) and capitulated-production pruning before the next
//!   phase—and inside the same `FowSession::execute_action` closure for `RespondDecision`
//!   (since `FowSession::mutate_world` is rejected during `Stage2Strategic`)—followed by a supply
//!   recomputation.
//! - **Event & decision cadence:** [`evaluate_campaign_events`] fires every matching
//!   `one_shot == false` event on each invocation, and [`resolve_expired_pending_decisions`]
//!   resolves all pending prompts for `power` without an age check. Call
//!   [`evaluate_campaign_events`] at one deterministic cadence strictly *before* a power's
//!   `Stage2Strategic` phase and [`resolve_expired_pending_decisions`] strictly *after* it.
//! - **Victory & turn-advance ordering:** Run reconciliation and pruning before
//!   [`evaluate_victory`], check `world.turn_meta().victor.is_none()` between phases inside
//!   `FowSession::mutate_world` closures (because subsequent calls return `MatchEnded`), invoke
//!   `evaluate_victory(world, true)` while `turn` is still the round just finished, and skip
//!   `WorldState::advance_turn` once a victor is declared.

mod actions;
mod calendar;
mod capitulation;
mod conditions;
mod diplomacy;
mod effect_validation;
mod error;
mod events;
mod headroom;
mod hex_search;
mod hex_transfer;
mod spawning;
mod types;
#[cfg(test)]
mod unit_tests;
mod validation;
mod victory;

use sim_core::SimPhaseId;

pub use actions::execute_campaign_action;
pub use capitulation::evaluate_capitulations;
pub use conditions::evaluate_condition;
pub use error::{CampaignError, CampaignErrorCode};
pub use events::{evaluate_campaign_events, resolve_expired_pending_decisions};
pub use types::{
    CampaignActionOutcome, CampaignEventsReport, CapitulationReport, VictoryOutcome,
    annotate_campaign_events,
};
pub use validation::CampaignActionValidator;
pub use victory::{evaluate_victory, victory_points};

#[cfg(test)]
pub(crate) use calendar::campaign_date_for_turn;
#[cfg(test)]
pub(crate) use effect_validation::validate_static_effects;
#[cfg(test)]
pub(crate) use spawning::resolve_spawn_command_node;
#[cfg(test)]
pub(crate) use types::CampaignCalendarDate;

/// Reserved phase identifier for declarative campaign event condition evaluation and effects.
pub const PHASE_CAMPAIGN_EVENTS: SimPhaseId = SimPhaseId(300);
/// Reserved phase identifier for end-of-power-turn pending decision timeout auto-resolution.
pub const PHASE_PENDING_DECISION_TIMEOUT: SimPhaseId = SimPhaseId(310);
/// Reserved phase identifier for nation capitulation evaluation and territory/entity cleanup.
pub const PHASE_CAPITULATION_CHECK: SimPhaseId = SimPhaseId(320);
/// Reserved phase identifier for campaign victory condition and VP tiebreak evaluation.
pub const PHASE_VICTORY_CHECK: SimPhaseId = SimPhaseId(330);

/// Diplomatic alignment shift in basis points (`0.5%`) per IC spent in `InfluenceMinor`.
pub const INFLUENCE_BPS_PER_IC: u16 = 50;
/// Alignment magnitude (`100%`) at which `InfluenceMinor` immediately aligns an unaligned minor.
pub const MINOR_ALIGNMENT_JOIN_THRESHOLD_BPS: u16 = 10_000;
/// Maximum 1-based nesting depth enforced when evaluating `ConditionExpr` trees (`8`).
pub const MAX_CONDITION_DEPTH: usize = scenario_schema::MAX_EVENT_CONDITION_DEPTH as usize;
