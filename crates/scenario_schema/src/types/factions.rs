//! 3-tier `FactionsSpec` (`Side -> MajorPower -> MinorNation`) and LLM `RolesSpec` types.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{CommandNodeId, HexCoord, MajorPowerId, MinorNationId, RoleId, SideId, StageId};

/// The two playable sides in v1 scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayableSide {
    Allies,
    Axis,
}

/// Definition of a faction side (`Playable` or isolated 1:1 `Neutral`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum SideDef {
    Playable { side: PlayableSide },
    Neutral,
}

/// Playable major power definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MajorPowerDef {
    pub side_id: SideId,
    pub initial_belligerent: bool,
    pub initial_morale_bps: u16,
    pub initial_mobilization_bps: u16,
    pub capitulation_threshold_bps: u16,
    pub capital_hex: HexCoord,
}

/// Diplomatic lean toward a playable side for an unaligned neutral minor nation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialAlignment {
    pub side: PlayableSide,
    pub bps: u16,
}

/// Minor nation definition (pre-aligned, unaligned neutral, or `spawnable_midgame`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MinorNationDef {
    pub side_id: SideId,
    #[serde(default)]
    pub controlling_major_power: Option<MajorPowerId>,
    #[serde(default)]
    pub default_command_node_id: Option<CommandNodeId>,
    pub initial_belligerent: bool,
    #[serde(default)]
    pub initial_alignment: Option<InitialAlignment>,
    pub initial_morale_bps: u16,
    pub initial_mobilization_bps: u16,
    pub capitulation_threshold_bps: u16,
    pub capital_hex: HexCoord,
    pub spawnable_midgame: bool,
}

/// Complete 3-tier factions specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FactionsSpec {
    pub sides: BTreeMap<SideId, SideDef>,
    pub major_powers: BTreeMap<MajorPowerId, MajorPowerDef>,
    #[serde(default)]
    pub minor_nations: BTreeMap<MinorNationId, MinorNationDef>,
}

/// Fixed v1 LLM staff role archetypes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleArchetype {
    CivilianLeadership,
    IntelligenceOffice,
    HighCommand,
    TheaterBranchCommander,
}

/// Monotonically ordered staff cycle phases (`Report < Strategic < Operational`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaffStagePhase {
    Report,
    Strategic,
    Operational,
}

/// One sequential wave in `RolesSpec::staff_cycle`; roles within a stage run in parallel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StaffStageDef {
    pub stage_id: StageId,
    pub phase: StaffStagePhase,
    pub roles: BTreeSet<RoleArchetype>,
}

/// Binding of a role to an archetype and owning `MajorPower`'s command node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoleBindingDef {
    pub archetype: RoleArchetype,
    pub command_node_id: CommandNodeId,
}

/// Complete LLM staff topology specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RolesSpec {
    pub staff_cycle: Vec<StaffStageDef>,
    pub power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>,
}
