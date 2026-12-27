//! Closed, strictly non-reflecting Fog-of-War and action-validation error taxonomies (`CINV-2`).

use serde::{Deserialize, Serialize};

/// Machine-readable error codes returned across visibility, projection, tracker, and session APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FowErrorCode {
    /// Side identifier is not declared in the scenario.
    UnknownSide,
    /// Neutral side is unspawned or vacated, or target major power has capitulated.
    InactiveSide,
    /// Major power identifier does not exist in the world state.
    UnknownPower,
    /// Command node identifier does not exist in the world state.
    UnknownCommandNode,
    /// Command node is not of the required hierarchy kind (such as `TheaterBranchCommand`).
    InvalidCommandNodeKind,
    /// Major power or command node ownership does not match the caller's side or power scope.
    OwnershipMismatch,
    /// Supplied `WorldState` does not match the tracker's bound `ScenarioBundleHash`.
    ScenarioMismatch,
    /// Supplied hex identifier or coordinate lies outside map bounds.
    OutOfBounds,
    /// Live observer projection was requested while `victor.is_none()`.
    ObserverNotAllowed,
    /// Operation is illegal in the current `TurnExecutionStage` or for a non-active side during Stage 2.
    StageViolation,
    /// Operation cannot execute after a campaign victor has been declared.
    MatchEnded,
    /// Revision or epoch counter reached its integer ceiling prior to mutation.
    IntegerOverflow,
    /// Underlying `sim_core` invariant or mutator returned an error.
    SimCoreError,
    /// Untrusted wire JSON failed parsing or structural validation.
    SerializationError,
}

/// Strictly non-reflecting Fog-of-War engine error backed by a static message template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct FowError {
    /// Machine-readable failure classification.
    pub code: FowErrorCode,
    /// Static non-reflecting diagnostic message.
    pub message: &'static str,
}

impl FowError {
    /// Constructs a crate-internal [`FowError`] from a closed code and static template.
    pub(crate) const fn new(code: FowErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}

/// Machine-readable error codes returned by read-only action validation (`CINV-4`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ValidationErrorCode {
    /// Campaign has already ended with a declared victor.
    MatchEnded,
    /// Active power is missing, capitulated, or does not belong to the viewing side.
    NotActivePower,
    /// Action variant is disallowed during the current turn execution stage.
    WrongTurnPhase,
    /// No domain validator is mounted for the action's domain.
    DomainNotSupported,
    /// Referenced entity does not exist within the viewing side's visible projection.
    UnknownVisibleEntity,
    /// Referenced entity is not controlled by the active major power.
    NotOwnedByActivePower,
    /// Action requires belligerent war status.
    BelligerentRequired,
    /// Target hex or path coordinate lies outside map bounds.
    OutOfBounds,
    /// Target hex terrain is incompatible with the requested action.
    InvalidTerrain,
    /// Target hex is already occupied.
    TargetOccupied,
    /// Unit or task force lacks sufficient movement points.
    InsufficientMovementPoints,
    /// Entity has already acted this turn.
    AlreadyActed,
    /// Active power lacks required IC, fuel, manpower, or material stockpiles.
    InsufficientResources,
    /// Target or assigned command node is invalid for the operation.
    InvalidCommandNode,
    /// Action target violates domain targeting rules.
    InvalidTarget,
    /// Action violates a general domain rule.
    RuleViolation,
}

/// Strictly non-reflecting action validation error constructed solely from static templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
#[error("[{code:?}] {message}")]
pub struct ValidationError {
    code: ValidationErrorCode,
    message: String,
}

impl ValidationError {
    /// Constructs a [`ValidationError`] from a closed code and a static non-reflecting template.
    pub fn new(code: ValidationErrorCode, message: &'static str) -> Self {
        Self {
            code,
            message: message.to_owned(),
        }
    }

    /// Returns the closed machine-readable [`ValidationErrorCode`].
    pub const fn code(&self) -> ValidationErrorCode {
        self.code
    }

    /// Returns the static diagnostic template string.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// Combined error returned by `FowSession::execute_action` and `SimulationEngine::apply_action`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
pub enum ApplyActionError {
    /// Action failed read-only pre-mutation validation.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// Session or engine boundary failed while executing or recording the action.
    #[error(transparent)]
    Engine(#[from] FowError),
}
