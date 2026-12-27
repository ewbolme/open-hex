//! Stage 3 ground, air, naval, and bundled theater plan wire DTOs (`design.md` §2.2.2).

use serde::{Deserialize, Serialize};
use sim_core::{
    AirDirectiveKind, AirWingId, CommandNodeId, ConvoyMissionKind, ConvoyRouteId, HexCoord,
    MajorPowerId, NationId, RoleId, ShipId, TaskForceId, UnitId,
};

/// High-level ground operational posture governing Phase C movement, attack, and entrenchment rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum OperationalPosture {
    /// Aggressively advances toward targets and attacks legal adjacent hostiles.
    Offensive,
    /// Advances toward objectives while engaging advantageous adjacent hostiles.
    Balanced,
    /// Holds and entrenches positions, attacking only enemies occupying or blocking targets.
    Defensive,
    /// Remains stationary and entrenches eligible ready ground units.
    Hold,
}

/// Tagged ground operational objective within an [`OperationalPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroundObjective {
    /// Advance to and seize a target land hex.
    CaptureHex {
        /// Target land hex coordinate.
        target_hex: HexCoord,
        /// Objective priority weight (higher takes precedence).
        priority: u8,
        /// Explicit assigned land unit identifiers (empty enables idle-unit assignment).
        assigned_units: Vec<UnitId>,
    },
    /// Defend a target land hex with optional entrenchment.
    HoldHex {
        /// Target land hex coordinate.
        target_hex: HexCoord,
        /// Objective priority weight (higher takes precedence).
        priority: u8,
        /// Whether occupying units should entrench when eligible.
        entrench: bool,
        /// Explicit assigned land unit identifiers (empty enables idle-unit assignment).
        assigned_units: Vec<UnitId>,
    },
    /// Advance sequentially along an ordered axis of land hex waypoints.
    AdvanceAxis {
        /// Ordered land hex waypoints (`1..=MAX_WAYPOINTS_PER_OBJECTIVE`).
        waypoints: Vec<HexCoord>,
        /// Objective priority weight (higher takes precedence).
        priority: u8,
        /// Explicit assigned land unit identifiers (empty enables idle-unit assignment).
        assigned_units: Vec<UnitId>,
    },
    /// Relocate a subtree `FieldHq` toward a target land hex.
    RelocateFieldHq {
        /// Subtree `FieldHq` command node identifier.
        command_node_id: CommandNodeId,
        /// Desired land hex coordinate for the Field HQ.
        target_hex: HexCoord,
    },
}

/// Ground theater operational plan submitted for a single theater command subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct OperationalPlan {
    /// Active major power owning this theater plan.
    pub major_power_id: MajorPowerId,
    /// Target `TheaterBranchCommand` root identifier.
    pub theater_command_id: CommandNodeId,
    /// Staff role identifier submitting this plan.
    pub role_id: RoleId,
    /// 1-based campaign turn number for which this plan was authored.
    pub turn: u32,
    /// Ground operational posture.
    pub posture: OperationalPosture,
    /// Ordered list of ground objectives (`<= MAX_PLAN_OBJECTIVES`).
    pub objectives: Vec<GroundObjective>,
    /// Optional non-simulation planner notes (`<= MAX_PLAN_NOTES_BYTES` UTF-8 bytes).
    pub notes: Option<String>,
}

/// Air wing directive entry within an [`AirDirectivePlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AirWingObjective {
    /// Subtree air wing identifier.
    pub air_wing_id: AirWingId,
    /// Air operational directive kind.
    pub directive: AirDirectiveKind,
    /// Target sector center hex coordinate.
    pub target_hex: HexCoord,
    /// Mission radius in hexes.
    pub radius_hexes: u8,
    /// Optional friendly airfield destination for rebasing prior to directive assignment.
    pub rebase_to_airfield: Option<HexCoord>,
}

/// Air theater directive plan submitted for a single theater command subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct AirDirectivePlan {
    /// Active major power owning this theater plan.
    pub major_power_id: MajorPowerId,
    /// Target `TheaterBranchCommand` root identifier.
    pub theater_command_id: CommandNodeId,
    /// Staff role identifier submitting this plan.
    pub role_id: RoleId,
    /// 1-based campaign turn number for which this plan was authored.
    pub turn: u32,
    /// Ordered list of air wing directives (`<= MAX_PLAN_OBJECTIVES`).
    pub directives: Vec<AirWingObjective>,
    /// Optional non-simulation planner notes (`<= MAX_PLAN_NOTES_BYTES` UTF-8 bytes).
    pub notes: Option<String>,
}

/// Tagged naval mission objective within a [`NavalMissionPlan`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NavalObjective {
    /// Move or patrol a task force to a target sea hex.
    PatrolOrMove {
        /// Subtree task force identifier.
        task_force_id: TaskForceId,
        /// Target sea hex coordinate.
        target_hex: HexCoord,
    },
    /// Assign or clear a convoy escort/raid mission on a convoy route.
    ConvoyMission {
        /// Subtree task force identifier.
        task_force_id: TaskForceId,
        /// Target convoy route identifier.
        route_id: ConvoyRouteId,
        /// Convoy mission assignment kind.
        mission: ConvoyMissionKind,
    },
    /// Approach and launch a naval strike against a target sea hex.
    NavalStrike {
        /// Subtree task force identifier.
        task_force_id: TaskForceId,
        /// Target sea hex coordinate.
        target_hex: HexCoord,
    },
    /// Move adjacent to a coastal ground unit and embark it aboard the task force.
    EmbarkUnit {
        /// Subtree carrying task force identifier.
        task_force_id: TaskForceId,
        /// Subtree non-embarked coastal ground unit identifier.
        unit_id: UnitId,
    },
    /// Move adjacent to a friendly coastal land hex and disembark an embarked unit.
    DisembarkUnit {
        /// Subtree carrying task force identifier.
        task_force_id: TaskForceId,
        /// Embarked ground unit identifier aboard `task_force_id`.
        unit_id: UnitId,
        /// Destination friendly coastal land hex coordinate.
        target_hex: HexCoord,
    },
    /// Move adjacent to a coastal land hex and launch an amphibious assault.
    AmphibiousLanding {
        /// Subtree carrying task force identifier.
        task_force_id: TaskForceId,
        /// Embarked ground unit identifier aboard `task_force_id`.
        unit_id: UnitId,
        /// Target coastal land hex coordinate.
        target_hex: HexCoord,
    },
    /// Assemble docked port ships into a new task force on an adjacent sea hex.
    AssembleFleet {
        /// Friendly port land hex coordinate.
        port_hex: HexCoord,
        /// Docked port ship identifiers (`1..=MAX_SHIPS_PER_FLEET`).
        ship_ids: Vec<ShipId>,
        /// Adjacent sea hex coordinate where the task force deploys.
        sea_hex: HexCoord,
        /// Owning nation controlled by the active major power.
        owner_nation: NationId,
    },
    /// Move adjacent to a friendly port and disband the task force into port.
    ReturnToPort {
        /// Subtree task force identifier.
        task_force_id: TaskForceId,
        /// Destination friendly port hex coordinate.
        port_hex: HexCoord,
    },
}

/// Naval theater mission plan submitted for a single theater command subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct NavalMissionPlan {
    /// Active major power owning this theater plan.
    pub major_power_id: MajorPowerId,
    /// Target `TheaterBranchCommand` root identifier.
    pub theater_command_id: CommandNodeId,
    /// Staff role identifier submitting this plan.
    pub role_id: RoleId,
    /// 1-based campaign turn number for which this plan was authored.
    pub turn: u32,
    /// Ordered list of naval mission objectives (`<= MAX_PLAN_OBJECTIVES`).
    pub missions: Vec<NavalObjective>,
    /// Optional non-simulation planner notes (`<= MAX_PLAN_NOTES_BYTES` UTF-8 bytes).
    pub notes: Option<String>,
}

/// Combined Stage 3 theater plan bundle spanning optional ground, air, and naval sub-plans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TheaterPlanBundle {
    /// Optional ground operational plan.
    pub operational: Option<OperationalPlan>,
    /// Optional air directive plan.
    pub air: Option<AirDirectivePlan>,
    /// Optional naval mission plan.
    pub naval: Option<NavalMissionPlan>,
}
