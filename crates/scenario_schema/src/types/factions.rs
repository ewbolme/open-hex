//! 3-tier `FactionsSpec` (`Side -> MajorPower -> MinorNation`) and LLM `RolesSpec` types.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Deserializer, Serialize};

use super::{CommandNodeId, HexCoord, MajorPowerId, MinorNationId, RoleId, SideId, StageId};

/// The two playable sides in v1 scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum PlayableSide {
    /// Allied powers side.
    Allies,
    /// Axis powers side.
    Axis,
}

/// Definition of a faction side (`Playable` or isolated 1:1 `Neutral`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SideDef {
    /// One of the two required playable sides (`Allies` or `Axis`).
    Playable {
        /// Which playable side this entry represents.
        side: PlayableSide,
    },
    /// Isolated neutral side owned 1:1 by a single unaligned or `spawnable_midgame` minor nation.
    Neutral,
}

impl<'de> Deserialize<'de> for SideDef {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        SideDefWire::deserialize(deserializer).map(Self::from)
    }
}

/// Strict empty-object marker enforcing `deny_unknown_fields` on unit-like tagged variants
/// (`serde-rs/serde#2294`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyObject {}

/// Private deserialization wire representation for [`SideDef`] enforcing `deny_unknown_fields`
/// on `Neutral` (`serde-rs/serde#2294`).
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum SideDefWire {
    Playable { side: PlayableSide },
    Neutral(EmptyObject),
}

impl From<SideDefWire> for SideDef {
    fn from(wire: SideDefWire) -> Self {
        match wire {
            SideDefWire::Playable { side } => Self::Playable { side },
            SideDefWire::Neutral(EmptyObject {}) => Self::Neutral,
        }
    }
}

/// Playable major power definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorPowerDef {
    /// Must reference a `SideDef::Playable` entry in `FactionsSpec::sides`.
    pub side_id: SideId,
    /// Whether this major power starts at war on turn 0.
    pub initial_belligerent: bool,
    /// Starting national morale in basis points (`0..=10_000`).
    pub initial_morale_bps: u16,
    /// Starting industrial mobilization in basis points (`0..=10_000`).
    pub initial_mobilization_bps: u16,
    /// Morale/VP capitulation threshold in basis points (`0..=10_000`).
    pub capitulation_threshold_bps: u16,
    /// Land capital hex (must be owned by this major power at turn 0).
    pub capital_hex: HexCoord,
}

/// Diplomatic lean toward a playable side for an unaligned neutral minor nation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct InitialAlignment {
    /// Playable side toward which the unaligned minor leans.
    pub side: PlayableSide,
    /// Alignment magnitude in basis points (`0..=10_000`; `0` normalizes to `None`).
    pub bps: u16,
}

/// Minor nation definition (pre-aligned, unaligned neutral, or `spawnable_midgame`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinorNationDef {
    /// Playable side (if aligned) or isolated 1:1 `Neutral` side (if unaligned/spawnable).
    pub side_id: SideId,
    /// Controlling major power when pre-aligned at turn 0, or `None` when unaligned/spawnable.
    #[serde(default)]
    pub controlling_major_power: Option<MajorPowerId>,
    /// Active command node (`TheaterBranchCommand` or `FieldHq`) for pre-aligned minors; `None` when unaligned.
    #[serde(default)]
    pub default_command_node_id: Option<CommandNodeId>,
    /// Whether this minor starts at war on turn 0 (must be `false` when unaligned).
    pub initial_belligerent: bool,
    /// Optional diplomatic lean (permitted only for non-spawnable unaligned neutrals; `bps == 0` normalizes to `None`).
    #[serde(default)]
    pub initial_alignment: Option<InitialAlignment>,
    /// Starting morale in basis points (`0..=10_000`).
    pub initial_morale_bps: u16,
    /// Starting mobilization in basis points (`0..=10_000`).
    pub initial_mobilization_bps: u16,
    /// Capitulation threshold in basis points (`0..=10_000`).
    pub capitulation_threshold_bps: u16,
    /// Land capital hex (must be owned by this minor at turn 0 unless `spawnable_midgame == true`).
    pub capital_hex: HexCoord,
    /// If `true`, starts absent from the map and is created dynamically via `EventEffect::SpawnMinorNation`.
    pub spawnable_midgame: bool,
}

/// Complete 3-tier factions specification (`Side -> MajorPower -> MinorNation`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionsSpec {
    /// Exactly two playable sides (`Allies`, `Axis`) plus one isolated `Neutral` side per unaligned/spawnable minor.
    pub sides: BTreeMap<SideId, SideDef>,
    /// Playable major powers (`<= MAX_MAJOR_POWERS`; slugs globally disjoint from `minor_nations`).
    pub major_powers: BTreeMap<MajorPowerId, MajorPowerDef>,
    /// Pre-aligned, unaligned neutral, and `spawnable_midgame` minor nations.
    #[serde(default)]
    pub minor_nations: BTreeMap<MinorNationId, MinorNationDef>,
}

/// Fixed v1 LLM staff role archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RoleArchetype {
    /// National political/diplomatic leadership (`Strategic` phase; binds to `NationalHighCommand`).
    CivilianLeadership,
    /// National intelligence analysis (`Strategic` phase; binds to `NationalHighCommand`).
    IntelligenceOffice,
    /// National strategic military command (`Strategic` phase; binds to `NationalHighCommand`).
    HighCommand,
    /// Theater/branch operational command (`Report` & `Operational` phases; binds 1:1 to `TheaterBranchCommand`).
    TheaterBranchCommander,
}

/// Monotonically ordered staff cycle phases (`Report < Strategic < Operational`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum StaffStagePhase {
    /// Initial theater reporting wave (`TheaterBranchCommander`).
    Report,
    /// National strategic planning wave (`CivilianLeadership`, `IntelligenceOffice`, `HighCommand`).
    Strategic,
    /// Theater operational execution wave (`TheaterBranchCommander`).
    Operational,
}

/// One sequential wave in `RolesSpec::staff_cycle`; roles within a stage run in parallel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct StaffStageDef {
    /// Unique identifier for this staff wave across `staff_cycle`.
    pub stage_id: StageId,
    /// Phase governing role-archetype compatibility and monotonic ordering.
    pub phase: StaffStagePhase,
    /// Non-empty set of role archetypes executing concurrently in this wave.
    pub roles: BTreeSet<RoleArchetype>,
}

/// Binding of a role to an archetype and owning `MajorPower`'s command node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct RoleBindingDef {
    /// Role archetype assigned to this staff seat.
    pub archetype: RoleArchetype,
    /// Command node owned by the enclosing `MajorPower` (`NationalHighCommand` or `TheaterBranchCommand`).
    pub command_node_id: CommandNodeId,
}

/// Complete LLM staff topology specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RolesSpec {
    /// Non-empty sequential wave list (`1..=MAX_STAFF_STAGES`) preserving authored execution order.
    pub staff_cycle: Vec<StaffStageDef>,
    /// Per-`MajorPower` role tables (`RoleId` uniqueness scoped per `MajorPower` per `REV-057`).
    pub power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>,
}
