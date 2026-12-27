//! Closed panic-free error taxonomy for `sim_core` (`RSK-123`).

use serde::{Deserialize, Serialize};

/// Closed set of failure classes returned by `sim_core` constructors, mutators, math helpers,
/// checkpoint loaders, and wire deserializers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SimErrorCode {
    /// Scenario bundle failed static or canonical validation.
    InvalidScenario,
    /// Schema, ruleset, hash, or memory-envelope version did not match expected constants.
    VersionMismatch,
    /// Coordinate, index, tech tier, veterancy, or basis-point value fell outside valid bounds.
    OutOfBounds,
    /// Hex terrain or facility level does not support the requested operation.
    InvalidTerrain,
    /// Referenced nation, entity, command node, zone, track, route, or event does not exist.
    UnknownEntity,
    /// Attempted to insert an entity or command node with an already-occupied identifier.
    DuplicateEntity,
    /// Target land hex already contains a non-embarked primary ground unit.
    HexOccupied,
    /// Operation would violate global ship conservation across ports and task forces.
    ShipConservationViolation,
    /// Operation would violate the acyclic single-owner 3-tier command hierarchy.
    CommandTreeViolation,
    /// Operation would violate `RoleTopology` or `power_roles` invariants.
    RoleTopologyViolation,
    /// Major power already reached `MAX_THEATERS_PER_POWER` theater commands.
    TheaterLimitExceeded,
    /// Operation attempted to alter or mismatch an immutable faction `SideId`.
    ImmutableSideViolation,
    /// Operation requires pair-wise or controlling-power belligerent war status.
    BelligerentRequired,
    /// Requested state transition is illegal for the current entity or campaign state.
    InvalidStateTransition,
    /// Checked integer arithmetic or sequence allocation overflowed or underflowed.
    IntegerOverflow,
    /// Wire integer exceeded the JSON-safe JavaScript integer ceiling `±MAX_JS_SAFE_INT`.
    InvalidSafeInteger,
    /// Payload SHA-256 digest did not match the declared `DigestHex`.
    DigestMismatch,
    /// Payload size exceeded `MAX_MEMORY_PAYLOAD_BYTES`.
    PayloadTooLarge,
    /// Wire JSON or checkpoint deserialization failed without reflecting untrusted input.
    SerializationError,
}

/// Strictly non-reflecting typed simulation error carrying a closed [`SimErrorCode`] and a static
/// diagnostic message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[error("[{code:?}] {message}")]
pub struct SimError {
    /// Machine-readable failure classification.
    pub code: SimErrorCode,
    /// Fixed static diagnostic summary (never reflects untrusted input).
    pub message: &'static str,
}

impl SimError {
    /// Constructs a `SimError` from a closed code and a static diagnostic template.
    pub const fn new(code: SimErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }
}
