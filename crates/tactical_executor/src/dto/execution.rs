//! Stage 2a own-side delta summary and `TacticalExecutor` request/response wire DTOs
//! (`design.md` §2.2.2).

use std::collections::BTreeMap;

use fog_of_war::{CombatReport, FilteredDomainEvent, FowErrorCode, PowerEconomyView};
use serde::{Deserialize, Serialize};
use sim_core::{
    CommandNodeId, DigestHex, EventId, MajorPowerId, MaterialId, NationId, RoleId, SafeI64,
    TechTrackId, TurnAction,
};

use super::plans::TheaterPlanBundle;
use super::seed::MatchSeedHex;

/// Strictly own-side economic, research, production, belligerency, and decision delta summary
/// derived across Stage 2a strategic orders (`CINV-2`, `RSK-072`, `RSK-125`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct Stage2aDeltaSummary {
    /// Active major power whose own-side Stage 2a changes are summarized.
    pub major_power_id: MajorPowerId,
    /// 1-based campaign turn number.
    pub turn: u32,
    /// Number of Stage 2 actions committed during the current Stage 2 session.
    pub committed_action_count: u32,
    /// Active major power's economy stockpile snapshot before Stage 2a orders.
    pub economy_before: PowerEconomyView,
    /// Active major power's economy stockpile snapshot after Stage 2a orders.
    pub economy_after: PowerEconomyView,
    /// Net change in fuel stockpile (`after - before`).
    pub fuel_delta: SafeI64,
    /// Net change in manpower reserve (`after - before`).
    pub manpower_delta: SafeI64,
    /// Net change in available industrial capacity (`after - before`).
    pub available_ic_delta: SafeI64,
    /// Non-zero raw material stockpile deltas keyed by `MaterialId`.
    pub material_deltas: BTreeMap<MaterialId, SafeI64>,
    /// Tech tracks whose unlocked tier increased, mapped to their new unlocked tier (`after_tier`).
    pub unlocked_tech_tier_changes: BTreeMap<TechTrackId, u8>,
    /// Net increase in queued production items for `major_power_id`.
    pub newly_queued_production_count: u32,
    /// Public nations transitioning from `belligerent == false` to `true`, sorted ascending.
    pub belligerent_changed_to_true: Vec<NationId>,
    /// Pending decisions owned by `major_power_id` resolved during Stage 2, sorted ascending.
    pub resolved_pending_decisions: Vec<EventId>,
}

/// Policy applied when a theater plan bundle or sub-plan degrades completely or is absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum FallbackPolicyMode {
    /// Fall back directly to ground hold/entrenchment and air/naval no-op.
    Hold,
    /// Replay the corresponding domain from `prior_plan` before falling through to `Hold`.
    RepeatPriorPlan,
}

/// Tactical domain discriminator for degraded-objective diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum TacticalDomain {
    /// Ground operational domain.
    Ground,
    /// Air directives domain.
    Air,
    /// Naval missions domain.
    Naval,
}

/// Closed reason codes explaining why an objective or sub-plan degraded during validation or
/// execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DegradedObjectiveReason {
    /// Referenced entity belongs to a different command subtree of the active power.
    OutOfSubtree,
    /// Referenced entity or nation is not controlled by the active major power.
    ForeignOwner,
    /// Referenced entity does not exist in the active side's Fog-of-War view.
    EntityNotFound,
    /// Target coordinate lies outside map bounds.
    OutOfBounds,
    /// Target hex, terrain, facility, embarkation state, or range violates domain spatial rules.
    InvalidSpatialTarget,
    /// Entity was already claimed by an earlier or higher-priority objective.
    DuplicateAssignment,
    /// Engine returned `ValidationErrorCode::DomainNotSupported` for the planned action.
    DomainNotSupported,
    /// Objective failed nested-vector cap checks or engine action validation.
    ValidationRejected,
    /// Bounded pathfinding found no legal progress toward the planned objective target.
    UnreachableTarget,
    /// Sub-plan header ownership, turn, objective cap, or notes ceiling failed verification.
    PlanOwnershipRejected,
}

/// Structured record describing one degraded objective or rejected sub-plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DegradedObjectiveNote {
    /// Tactical domain containing the degraded objective or sub-plan.
    pub domain: TacticalDomain,
    /// Original 0-based objective index within the submitted sub-plan (`None` for whole-plan errors).
    pub objective_index: Option<u32>,
    /// Closed reason classifying why the entry degraded.
    pub reason: DegradedObjectiveReason,
    /// `true` when this note originated while replaying `prior_plan`.
    pub from_prior_plan: bool,
}

/// Machine-readable mid-execution halt code returned in [`TacticalHaltError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TacticalHaltCode {
    /// Underlying `SimulationEngine` returned a `FowError` mid-execution.
    FowError,
    /// Checked `ai_step_seq` increment or `u32` conversion overflowed mid-execution.
    IntegerOverflow,
    /// `apply_action` returned `ApplyActionError::Validation` after `validate_action` succeeded.
    UnexpectedValidationFailure,
}

/// Non-fatal mid-execution halt payload preserving all already-committed actions and state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TacticalHaltError {
    /// Machine-readable halt classification.
    pub code: TacticalHaltCode,
    /// Underlying `FowErrorCode` when `code == TacticalHaltCode::FowError`.
    pub fow_error_code: Option<FowErrorCode>,
}

/// Request payload passed to [`crate::TacticalExecutor::execute_theater_plan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TacticalExecuteRequest {
    /// 64-bit match seed encoded as canonical 16-char lowercase hex for isolated `AiRngKey` draws.
    pub match_seed: MatchSeedHex,
    /// Active major power executing this theater plan.
    pub major_power_id: MajorPowerId,
    /// Theater commander role identifier executing this request.
    pub role_id: RoleId,
    /// Root `TheaterBranchCommand` node defining command-subtree ownership scope.
    pub theater_command_id: CommandNodeId,
    /// Optional current-turn theater plan bundle (`None` triggers full-theater fallback).
    pub plan: Option<TheaterPlanBundle>,
    /// Fallback policy when a domain plan is absent, rejected, or fully degraded.
    pub fallback_mode: FallbackPolicyMode,
    /// Optional prior-turn theater plan bundle consulted under `FallbackPolicyMode::RepeatPriorPlan`.
    pub prior_plan: Option<TheaterPlanBundle>,
}

/// Response payload returned by [`crate::TacticalExecutor::execute_theater_plan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TacticalExecuteResponse {
    /// Committed turn actions pushed strictly after `engine.apply_action` returned `Ok`.
    pub applied_actions: Vec<TurnAction>,
    /// Aggregated active-side filtered domain events from all committed actions.
    pub events: Vec<FilteredDomainEvent>,
    /// Aggregated active-side filtered combat reports from all committed actions.
    pub combat_reports: Vec<CombatReport>,
    /// `true` iff any domain activated `FallbackPolicy`.
    pub fallback_used: bool,
    /// Deterministically ordered diagnostics for degraded objectives and rejected sub-plans.
    pub degraded_objectives: Vec<DegradedObjectiveNote>,
    /// `true` iff any committed live action expanded active-side visibility.
    pub visibility_expanded: bool,
    /// Exact count of `AiRngKey` tie-breaking draws performed during execution.
    pub ai_steps_executed: u32,
    /// Canonical SHA-256 `WorldStateHash` immediately after execution completed or halted.
    pub final_state_hash: DigestHex,
    /// Optional mid-execution halt metadata when execution stopped early with partial commits.
    pub halted_error: Option<TacticalHaltError>,
}
