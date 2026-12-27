//! Public domain structs for calendar dates, turn progression cursors, ground action outcomes,
//! hex capture outcomes, and ground combat requests.

use fog_of_war::{AnnotatedDomainEvent, CombatDomain, RawCombatReport};
use sim_core::{FixedAttachmentState, HexId, MajorPowerId, PlayableSide, SimPhaseId, UnitId};

/// Exact proleptic Gregorian calendar date derived from a scenario `CalendarSpec` and turn number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CalendarDate {
    /// Astronomical signed Gregorian year.
    pub year: i32,
    /// Calendar month in `1..=12`.
    pub month: u8,
    /// Day of month in `1..=31`.
    pub day: u8,
}

/// Target turn progression cursor returned by [`crate::compute_next_turn_cursor`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnCursor {
    /// 1-based campaign turn number.
    pub turn: u32,
    /// Active playable faction side.
    pub active_side: PlayableSide,
    /// Active playable major power on `active_side`.
    pub active_power: MajorPowerId,
}

/// Annotated domain events and unfiltered combat reports emitted by a ground action or combat kernel.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GroundActionOutcome {
    /// Ground-truth domain events paired with pre-mutation side attribution.
    pub events: Vec<AnnotatedDomainEvent>,
    /// Unfiltered combat reports queued for `fog_of_war` per-side redaction.
    pub combat_reports: Vec<RawCombatReport>,
}

/// Result summary returned by [`crate::capture_land_hex`] after ownership transfer and overrun reconciliation.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HexCaptureOutcome {
    /// `true` iff hex ownership changed; `false` when the prior owner already shared friendly access.
    pub captured: bool,
    /// Exact infrastructure damage delta written to the captured hex.
    pub infra_damage_delta: u16,
    /// Non-friendly fixed attachments removed from the hex in ascending `AttachmentId` order.
    pub removed_attachments: Vec<FixedAttachmentState>,
    /// Annotated domain events emitted by the capture.
    pub events: Vec<AnnotatedDomainEvent>,
}

/// Shared combat invocation parameters accepted by [`crate::resolve_ground_combat`] across deliberate
/// `AttackHex`, `SurpriseEncounter` ambushes, and Cut 10 `AmphibiousAssault`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroundCombatRequest {
    /// Engagement domain (`Ground`, `SurpriseAmbush`, or `Amphibious`).
    pub domain: CombatDomain,
    /// Reserved PRNG phase identifier for the engagement stream.
    pub phase_id: SimPhaseId,
    /// Attacking ground unit identifier.
    pub attacker_id: UnitId,
    /// Attacking hex (`LandHex` coordinate or carrying task force `sea_hex`).
    pub attacker_hex: HexId,
    /// Defending land-deployed ground unit identifier.
    pub defender_id: UnitId,
    /// Defending land hex identifier.
    pub target_hex: HexId,
    /// Whether active matching `CombatSupportInput` modifiers apply.
    pub allow_combat_support: bool,
    /// Whether surviving outnumbered defenders may retreat or suffer encirclement attrition.
    pub allow_retreat: bool,
    /// Whether a surviving attacker advances into and captures a cleared `target_hex`.
    pub allow_advance_and_capture: bool,
    /// Additional additive attacker combat modifier in basis points.
    pub extra_attacker_bps: i32,
    /// Additional additive defender combat modifier in basis points.
    pub extra_defender_bps: i32,
}
