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

#[cfg(test)]
mod unit_tests;

use std::collections::BTreeMap;

use fog_of_war::{
    AnnotatedDomainEvent, DomainActionValidator, FowError, FowErrorCode, ValidationError,
    ValidationErrorCode, ValidationView,
};
use sim_core::{
    CalendarSpec, CampaignAction, CommandNodeId, CommandNodeState, ConditionExpr, DomainEvent,
    EventEffect, EventId, MajorPowerId, NationId, PlayableSide, SimPhaseId, StaticScenario,
    TurnAction, WorldState,
};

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

/// Closed, strictly non-reflecting error classification for `campaign_and_events`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CampaignErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Active or target major power has capitulated and cannot perform campaign operations.
    InactivePower,
    /// Domain precondition, entity lookup, static effect check, or input bound failed.
    PreconditionFailed,
    /// Turn number, calendar configuration, or proleptic Gregorian date is invalid.
    InvalidCalendar,
    /// Checked integer, day-ordinal, year narrowing, or `next_entity_seq` headroom overflowed.
    IntegerOverflow,
    /// Underlying `sim_core` query or mutator returned an error.
    SimCoreError,
}

/// Strictly non-reflecting error returned by `campaign_and_events` entry points.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct CampaignError {
    /// Machine-readable failure classification.
    pub code: CampaignErrorCode,
    /// Static non-reflecting diagnostic message template.
    pub message: &'static str,
}

impl CampaignError {
    /// Constructs a [`CampaignError`] from a closed error code and static message template.
    pub const fn new(code: CampaignErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

impl From<CampaignError> for FowError {
    fn from(_error: CampaignError) -> Self {
        Self {
            code: FowErrorCode::SimCoreError,
            message: "not implemented",
        }
    }
}

/// Crate-internal proleptic Gregorian calendar date returned by [`campaign_date_for_turn`].
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct CampaignCalendarDate {
    /// Astronomical proleptic Gregorian year.
    pub year: i32,
    /// Calendar month (`1..=12`).
    pub month: u8,
    /// Calendar day (`1..=31`).
    pub day: u8,
}

/// Host-only non-hashed telemetry returned by [`execute_campaign_action`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignActionOutcome {
    /// Industrial Capacity deducted from the active power (`0` outside `InfluenceMinor`).
    pub ic_spent: i64,
    /// Ground-truth domain events emitted in canonical execution order.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`evaluate_campaign_events`] and
/// [`resolve_expired_pending_decisions`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CampaignEventsReport {
    /// Event identifiers whose conditions evaluated `true` during this pass.
    pub triggered_events: Vec<EventId>,
    /// Event identifiers whose decision prompts were newly registered in `pending_decisions`.
    pub registered_decisions: Vec<EventId>,
    /// Pending decision identifiers automatically resolved via `default_option_id`.
    pub resolved_decisions: Vec<EventId>,
    /// Ground-truth domain events emitted in canonical execution order.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`evaluate_capitulations`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CapitulationReport {
    /// Nations capitulated during this pass in canonical `[Minor ASC, Major ASC]` order.
    pub capitulated_nations: Vec<NationId>,
    /// Ground-truth `HexCaptured` and `NationCapitulated` events emitted during cleanup.
    pub events: Vec<DomainEvent>,
}

/// Host-only non-hashed telemetry returned by [`evaluate_victory`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VictoryOutcome {
    /// Winning playable side once victory is declared, or `None` while the campaign continues.
    pub winner: Option<PlayableSide>,
    /// Total victory points controlled by active spawned Allies nations.
    pub allies_vp: i64,
    /// Total victory points controlled by active spawned Axis nations.
    pub axis_vp: i64,
    /// Emitted `VictoryTriggered` event if this call transitioned `victor` from `None` to `Some`.
    pub events: Vec<DomainEvent>,
}

/// Read-only Fog-of-War-safe validator for [`CampaignAction`] payloads mounted via
/// `fog_of_war::CompositeActionValidator::with_campaign`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CampaignActionValidator;

impl DomainActionValidator for CampaignActionValidator {
    /// Validates `action` strictly against allowlisted `view` and immutable `scenario`.
    ///
    /// # Errors
    ///
    /// Returns a strictly non-reflecting [`ValidationError`] in canonical guard and domain
    /// precedence order.
    fn validate(
        &self,
        _view: &ValidationView<'_>,
        _scenario: &StaticScenario,
        _action: &TurnAction,
    ) -> Result<(), ValidationError> {
        Err(ValidationError::new(
            ValidationErrorCode::UnknownVisibleEntity,
            "not implemented",
        ))
    }
}

/// Atomically pre-validates and executes `action` for `world.turn_meta().active_power` without
/// advancing `turn_meta.action_seq`.
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended, the active
/// power has capitulated, any domain precondition or static effect check fails, `next_entity_seq`
/// headroom overflows, or an underlying `sim_core` mutator fails.
pub fn execute_campaign_action(
    _world: &mut WorldState,
    _action: &CampaignAction,
) -> Result<CampaignActionOutcome, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Wraps Cut 9 ground-truth [`DomainEvent`]s with empty `fog_of_war::EventAttribution` metadata
/// for eager per-side redaction inside `FowSession`.
pub fn annotate_campaign_events(_events: &[DomainEvent]) -> Vec<AnnotatedDomainEvent> {
    Vec::new()
}

/// Pure trusted-host evaluator over all 10 [`ConditionExpr`] variants with full-AST validation
/// and `MAX_CONDITION_DEPTH` enforcement.
///
/// # Errors
///
/// Returns [`CampaignErrorCode::PreconditionFailed`] on malformed ASTs, excessive nesting depth,
/// unknown IDs, invalid keys, or out-of-range bounds; [`CampaignErrorCode::InvalidCalendar`] or
/// [`CampaignErrorCode::IntegerOverflow`] on invalid Gregorian dates or calendar overflow.
pub fn evaluate_condition(
    _world: &WorldState,
    _condition: &ConditionExpr,
) -> Result<bool, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Evaluates all eligible declarative campaign events in ascending `EventId` order, applying
/// effects and registering non-capitulated decision prompts (`PHASE_CAMPAIGN_EVENTS`).
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended or any
/// candidate event fails Phase-1 calendar, condition, static-effect, or `next_entity_seq`
/// headroom pre-validation.
pub fn evaluate_campaign_events(
    _world: &mut WorldState,
) -> Result<CampaignEventsReport, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Resolves all pending decisions targeting `power` in ascending `EventId` order via each prompt's
/// `default_option_id` (`PHASE_PENDING_DECISION_TIMEOUT`).
///
/// # Errors
///
/// Returns [`CampaignError`] with zero `WorldState` mutation if the match has ended, `power` is
/// unknown or capitulated, or any default-option effect fails Phase-1 static or cumulative
/// `next_entity_seq` headroom pre-validation.
pub fn resolve_expired_pending_decisions(
    _world: &mut WorldState,
    _power: &MajorPowerId,
) -> Result<CampaignEventsReport, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Runs the two-phase simultaneous-collapse nation capitulation snapshot, controlling-major
/// cascade, entity/attachment/`FieldHq` disbandment, and territory cleanup (`PHASE_CAPITULATION_CHECK`).
///
/// # Errors
///
/// Returns [`CampaignErrorCode::MatchEnded`] if a victor is already declared or
/// [`CampaignErrorCode::SimCoreError`] if an underlying `sim_core` query or mutator fails.
pub fn evaluate_capitulations(
    _world: &mut WorldState,
) -> Result<CapitulationReport, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Evaluates permanent campaign victory by total opposing major-power capitulation or end-of-round
/// `max_rounds` victory-point tiebreak (`PHASE_VICTORY_CHECK`).
///
/// # Errors
///
/// Returns [`CampaignErrorCode::SimCoreError`] if an underlying `sim_core` query or mutator fails.
pub fn evaluate_victory(
    _world: &mut WorldState,
    _is_end_of_round: bool,
) -> Result<VictoryOutcome, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Maps a 1-based campaign `turn` and scenario `calendar` to an exact proleptic Gregorian
/// [`CampaignCalendarDate`] using checked integer arithmetic.
#[allow(dead_code)]
pub(crate) fn campaign_date_for_turn(
    _calendar: &CalendarSpec,
    _turn: u32,
) -> Result<CampaignCalendarDate, CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Runs Phase-1 static validation over `effects` against immutable `scenario` registries
/// (excluding `next_entity_seq` headroom and runtime-mutable `command_node_id` lookup).
#[allow(dead_code)]
pub(crate) fn validate_static_effects(
    _scenario: &StaticScenario,
    _effects: &[EventEffect],
) -> Result<(), CampaignError> {
    Err(CampaignError::new(
        CampaignErrorCode::PreconditionFailed,
        "not implemented",
    ))
}

/// Resolves an operational (`TheaterBranchCommand` or `FieldHq`) command node for `controller`
/// using the §2.3.3 #6 fallback chain (`requested -> owner_default -> lowest theater -> lowest HQ`).
#[allow(dead_code)]
pub(crate) fn resolve_spawn_command_node(
    _command_nodes: &BTreeMap<CommandNodeId, CommandNodeState>,
    _controller: &MajorPowerId,
    _requested: Option<&CommandNodeId>,
    _owner_default: Option<&CommandNodeId>,
) -> Option<CommandNodeId> {
    None
}
