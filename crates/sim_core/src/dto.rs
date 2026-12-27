//! Cross-language wire DTOs (`codegen`-gated via `schemars` + `ts-rs`) and `MemoryEnvelope`
//! verification (`RSK-012`, `RSK-037`, `RSK-049`, `RSK-077`, `RSK-125`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingId, CommandNodeId, ConvoyRouteId, DecisionOptionId, EventId, HexCoord, MajorPowerId,
    MinorNationId, NationId, PlayableSide, RoleBindingDef, RoleId, ShipId, SideId, StaffStageDef,
    TaskForceId, TechTrackId, UnitId, UnitTypeId,
};
use serde::de;
use serde::{Deserialize, Deserializer, Serialize};
use sha2::{Digest, Sha256};

use crate::diplomacy::DiplomaticStatusView;
use crate::error::{SimError, SimErrorCode};
use crate::math::{DigestHex, SafeI64};
use crate::state::WorldState;
use crate::{MAX_MEMORY_PAYLOAD_BYTES, MEMORY_SCHEMA_VERSION};

/// Entity reference targetable by `GroundAction::ReassignCommand` and `WorldState::reassign_command`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandableEntityRef {
    /// Ground unit target.
    GroundUnit {
        /// Identifier of the ground unit.
        id: UnitId,
    },
    /// Port-stationed ship target.
    PortShip {
        /// Identifier of the port ship.
        id: ShipId,
    },
    /// Sea-deployed naval task force target.
    TaskForce {
        /// Identifier of the naval task force.
        id: TaskForceId,
    },
    /// Airfield-stationed air wing target.
    AirWing {
        /// Identifier of the air wing.
        id: AirWingId,
    },
}

/// Entity reference targetable by `EconomyAction::RefitEntity`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RefitEntityRef {
    /// Ground unit eligible for hardware refit.
    GroundUnit {
        /// Identifier of the ground unit.
        id: UnitId,
    },
    /// Port-stationed ship eligible for hardware refit.
    PortShip {
        /// Identifier of the port ship.
        id: ShipId,
    },
    /// Air wing eligible for hardware refit.
    AirWing {
        /// Identifier of the air wing.
        id: AirWingId,
    },
}

/// Wire convoy mission command kind (includes `Clear` to cancel an active mission).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ConvoyMissionKind {
    /// Assign task force to raid an enemy convoy route.
    Raid,
    /// Assign task force to escort a friendly convoy route.
    Escort,
    /// Clear the task force's active convoy mission.
    Clear,
}

/// Wire air wing directive command kind (includes `StandDown` to clear an active directive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum AirDirectiveKind {
    /// Contest airspace around the target hex.
    AirSuperiority,
    /// Provide tactical close air support to ground combat.
    CloseAirSupport,
    /// Interdict enemy supply and movement in the target sector.
    Interdiction,
    /// Bomb enemy factories and infrastructure.
    StrategicBombing,
    /// Conduct aerial reconnaissance and maritime patrol.
    ReconNavalPatrol,
    /// Clear the active directive and stand down.
    StandDown,
}

/// Ground-domain player/AI turn actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroundAction {
    /// Move a land ground unit along a sequence of adjacent hex coordinates.
    MoveUnit {
        /// Ground unit being moved.
        unit_id: UnitId,
        /// Ordered destination path of hex coordinates.
        path: Vec<HexCoord>,
    },
    /// Launch a ground combat attack against an adjacent hex.
    AttackHex {
        /// Attacking ground unit identifier.
        attacker_id: UnitId,
        /// Target hex coordinate.
        target_hex: HexCoord,
    },
    /// Dig in and increase entrenchment for a ground unit.
    EntrenchUnit {
        /// Entrenching ground unit identifier.
        unit_id: UnitId,
    },
    /// Relocate an on-map Field HQ to a friendly land hex.
    MoveFieldHq {
        /// Field HQ command node identifier.
        command_node_id: CommandNodeId,
        /// Destination land hex coordinate.
        target_hex: HexCoord,
    },
    /// Reassign an active combat entity to another same-power command node.
    ReassignCommand {
        /// Active entity being reassigned.
        target: CommandableEntityRef,
        /// Destination `TheaterBranchCommand` or `FieldHq` node.
        new_command_node_id: CommandNodeId,
    },
}

/// Economy, research, and production turn actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EconomyAction {
    /// Convert civilian factories into military factories on an owned land hex.
    ConvertCivilianFactory {
        /// Target owned land hex.
        hex: HexCoord,
        /// Number of civilian factories to convert.
        count: u16,
    },
    /// Construct new military factories on an owned land hex.
    BuildMilitaryFactory {
        /// Target owned land hex.
        hex: HexCoord,
        /// Number of military factories to construct.
        count: u16,
    },
    /// Develop a resource deposit mine on an owned land hex.
    DevelopMine {
        /// Target deposit hex coordinate.
        hex: HexCoord,
    },
    /// Spend IC to repair infrastructure damage on a land hex.
    RepairInfra {
        /// Target land hex coordinate.
        hex: HexCoord,
        /// Industrial capacity to spend.
        ic_spend: SafeI64,
    },
    /// Invest IC into a hardware technology track.
    InvestResearch {
        /// Target technology track identifier.
        tech_track_id: TechTrackId,
        /// Industrial capacity to invest.
        ic_spend: SafeI64,
    },
    /// Enqueue a new unit or ship in national production.
    QueueProduction {
        /// Unit type template to produce.
        unit_type_id: UnitTypeId,
        /// Target deployment hex coordinate.
        target_hex: HexCoord,
        /// Assigned `TheaterBranchCommand` or `FieldHq` node.
        command_node_id: CommandNodeId,
        /// Nation that will own the completed unit.
        owner_nation: NationId,
    },
    /// Reinforce a damaged ground unit.
    ReinforceGroundUnit {
        /// Target ground unit identifier.
        unit_id: UnitId,
    },
    /// Repair a damaged ship stationed in port.
    RepairPortShip {
        /// Target port ship identifier.
        ship_id: ShipId,
    },
    /// Reinforce a damaged air wing.
    ReinforceAirWing {
        /// Target air wing identifier.
        air_wing_id: AirWingId,
    },
    /// Upgrade an entity to the controlling power's latest unlocked hardware tech tier.
    RefitEntity {
        /// Target ground unit, port ship, or air wing.
        target: RefitEntityRef,
    },
}

/// Diplomatic and campaign-decision turn actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CampaignAction {
    /// Declare war against a non-same-side nation.
    DeclareWar {
        /// Target major power or minor nation.
        target: NationId,
    },
    /// Spend IC to diplomatically influence an unaligned neutral minor nation.
    InfluenceMinor {
        /// Target minor nation identifier.
        minor_nation_id: MinorNationId,
        /// Industrial capacity spent on diplomatic influence.
        ic_spend: SafeI64,
    },
    /// Respond to a pending declarative event decision prompt.
    RespondDecision {
        /// Pending event identifier.
        event_id: EventId,
        /// Selected decision option identifier.
        option_id: DecisionOptionId,
    },
}

/// Naval, amphibious, convoy, and air-operations turn actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum NavalAirAction {
    /// Assemble one or more port ships into a naval task force on an adjacent sea hex.
    AssembleTaskForce {
        /// Port hex holding the ships.
        port_hex: HexCoord,
        /// Non-empty list of port ship identifiers.
        ship_ids: Vec<ShipId>,
        /// Adjacent sea hex where the task force deploys.
        sea_hex: HexCoord,
        /// Assigned `TheaterBranchCommand` or `FieldHq` node.
        command_node_id: CommandNodeId,
        /// Nation owning the task force.
        owner_nation: NationId,
    },
    /// Disband a task force into an adjacent friendly port.
    DisbandTaskForce {
        /// Task force identifier.
        task_force_id: TaskForceId,
        /// Destination adjacent port hex.
        port_hex: HexCoord,
    },
    /// Move a naval task force along a sea-hex path.
    MoveTaskForce {
        /// Moving task force identifier.
        task_force_id: TaskForceId,
        /// Ordered sea-hex path.
        path: Vec<HexCoord>,
    },
    /// Attack an enemy naval target from a task force.
    NavalAttack {
        /// Attacking task force identifier.
        attacker_task_force_id: TaskForceId,
        /// Target sea hex coordinate.
        target_hex: HexCoord,
    },
    /// Embark a coastal ground unit onto an adjacent transport task force.
    EmbarkGroundUnit {
        /// Ground unit identifier.
        unit_id: UnitId,
        /// Carrying task force identifier.
        task_force_id: TaskForceId,
    },
    /// Disembark an embarked ground unit onto an adjacent friendly land hex.
    DisembarkGroundUnit {
        /// Carrying task force identifier.
        task_force_id: TaskForceId,
        /// Embarked ground unit identifier.
        unit_id: UnitId,
        /// Destination land hex coordinate.
        target_hex: HexCoord,
    },
    /// Conduct an amphibious assault from a task force onto an enemy coastal hex.
    AmphibiousAssault {
        /// Carrying task force identifier.
        task_force_id: TaskForceId,
        /// Assaulting embarked ground unit identifier.
        unit_id: UnitId,
        /// Target hostile coastal hex coordinate.
        target_hex: HexCoord,
    },
    /// Assign or clear a task force's convoy escort/raid mission.
    SetConvoyMission {
        /// Task force identifier.
        task_force_id: TaskForceId,
        /// Target convoy route identifier.
        route_id: ConvoyRouteId,
        /// Convoy mission action (`raid`, `escort`, or `clear`).
        mission: ConvoyMissionKind,
    },
    /// Rebase an air wing to another friendly airfield hex.
    RebaseAirWing {
        /// Air wing identifier.
        air_wing_id: AirWingId,
        /// Destination airfield hex coordinate.
        target_airfield_hex: HexCoord,
    },
    /// Assign or stand down an air wing's operational directive.
    SetAirDirective {
        /// Air wing identifier.
        air_wing_id: AirWingId,
        /// Operational directive kind.
        directive: AirDirectiveKind,
        /// Target sector center hex coordinate.
        target_hex: HexCoord,
        /// Operational radius around `target_hex`.
        radius_hexes: u8,
    },
}

/// Top-level 4-domain player/AI turn action (`EndTurn` is strictly excluded per `RSK-133`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "domain", rename_all = "snake_case", deny_unknown_fields)]
pub enum TurnAction {
    /// Ground movement, combat, entrenchment, and command action.
    Ground {
        /// Nested ground-domain action payload.
        action: GroundAction,
    },
    /// Economy, industry, research, production, and refit action.
    Economy {
        /// Nested economy-domain action payload.
        action: EconomyAction,
    },
    /// Diplomacy and campaign decision action.
    Campaign {
        /// Nested campaign-domain action payload.
        action: CampaignAction,
    },
    /// Naval, amphibious, convoy, and air-operations action.
    NavalAir {
        /// Nested naval/air-domain action payload.
        action: NavalAirAction,
    },
}

impl TurnAction {
    /// Deserializes a `TurnAction` from JSON without reflecting untrusted input in errors.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] on malformed JSON, unknown fields, or invalid
    /// wire values.
    pub fn from_json_str(raw: &str) -> Result<Self, SimError> {
        serde_json::from_str(raw).map_err(|_| {
            SimError::new(
                SimErrorCode::SerializationError,
                "failed to deserialize TurnAction JSON",
            )
        })
    }
}

/// Authoritative ground-truth simulation domain event stream (filtered by `fog_of_war` before UI/AI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DomainEvent {
    /// Ownership of a land hex transferred to a new nation.
    HexCaptured {
        /// Captured hex coordinate.
        hex: HexCoord,
        /// Previous owning nation, if any.
        old_owner: Option<NationId>,
        /// New owning nation.
        new_owner: NationId,
        /// Whether the hex contains a naval port.
        has_port: bool,
        /// Whether the hex contains an airfield.
        has_airfield: bool,
    },
    /// A major power or minor nation capitulated.
    NationCapitulated {
        /// Capitulating nation.
        nation: NationId,
        /// Playable side that forced the capitulation.
        victor_side: PlayableSide,
    },
    /// A moving ground unit halted due to an unexpected enemy encounter.
    SurpriseEncounter {
        /// Moving ground unit identifier.
        moving_unit_id: UnitId,
        /// Hex where movement halted.
        halting_hex: HexCoord,
        /// Hex containing the spotted enemy unit.
        spotted_enemy_hex: HexCoord,
        /// Identifier of the spotted enemy unit.
        spotted_enemy_unit_id: UnitId,
    },
    /// A moving ground unit halted upon entering enemy Zone of Control.
    ZocContact {
        /// Moving ground unit identifier.
        moving_unit_id: UnitId,
        /// Hex where movement halted.
        halted_hex: HexCoord,
        /// Adjacent enemy hexes projecting ZOC.
        contact_hexes: Vec<HexCoord>,
    },
    /// A naval task force halted upon encountering non-belligerent or neutral naval units.
    NonCombatSeaContact {
        /// Halted task force identifier.
        task_force_id: TaskForceId,
        /// Sea hex where movement halted.
        halted_hex: HexCoord,
        /// Sea hex containing the non-combat contact.
        neutral_hex: HexCoord,
    },
    /// A nation transitioned to belligerent war status.
    WarEntered {
        /// Nation entering war.
        nation: NationId,
        /// Immutable faction side of the nation.
        side_id: SideId,
    },
    /// An unaligned minor nation aligned with a controlling major power.
    MinorAligned {
        /// Aligned minor nation identifier.
        minor_nation_id: MinorNationId,
        /// Controlling major power identifier.
        controlling_major_power: MajorPowerId,
        /// Default command node assigned to the minor nation.
        command_node_id: CommandNodeId,
    },
    /// A mid-game spawnable minor nation entered the campaign.
    MinorSpawned {
        /// Spawned minor nation identifier.
        minor_nation_id: MinorNationId,
        /// Controlling major power identifier.
        controlling_major_power: MajorPowerId,
        /// Default command node assigned to the minor nation.
        command_node_id: CommandNodeId,
    },
    /// Ships and air wings stationed at a captured port or airfield were relocated or destroyed.
    FacilityReconciled {
        /// Captured facility hex coordinate.
        hex: HexCoord,
        /// Ships relocated to a friendly port.
        relocated_ships: Vec<ShipId>,
        /// Ships destroyed for lack of refuge.
        destroyed_ships: Vec<ShipId>,
        /// Air wings relocated to a friendly airfield.
        relocated_air_wings: Vec<AirWingId>,
        /// Air wings destroyed for lack of refuge.
        destroyed_air_wings: Vec<AirWingId>,
    },
    /// Campaign victory conditions were satisfied.
    VictoryTriggered {
        /// Winning playable side.
        winner: PlayableSide,
    },
}

impl DomainEvent {
    /// Deserializes a `DomainEvent` from JSON without reflecting untrusted input in errors.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] on malformed JSON, unknown fields, or invalid
    /// wire values.
    pub fn from_json_str(raw: &str) -> Result<Self, SimError> {
        serde_json::from_str(raw).map_err(|_| {
            SimError::new(
                SimErrorCode::SerializationError,
                "failed to deserialize DomainEvent JSON",
            )
        })
    }
}

/// Strictly coordinate-free strategic command node kind exposed in [`RoleTopology`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum RoleCommandNodeKind {
    /// Root national high command strategic node.
    NationalHighCommand,
    /// Strategic theater or service branch command node.
    TheaterBranchCommand,
}

/// Strategic command node summary in [`PowerRoleTopology`] (`children` contains strictly strategic
/// node keys; zero `FieldHq` IDs or coordinates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CommandNodeSummary {
    /// Strategic node tier (`national_high_command` or `theater_branch_command`).
    pub kind: RoleCommandNodeKind,
    /// Parent strategic node, or `None` for `NationalHighCommand`.
    pub parent: Option<CommandNodeId>,
    /// Child strategic nodes strictly closed over `PowerRoleTopology::command_tree`.
    pub children: BTreeSet<CommandNodeId>,
}

/// Per-major-power strategic command tree and staff role binding topology.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PowerRoleTopology {
    /// Immutable playable faction side of this major power.
    pub side_id: SideId,
    /// Root `NationalHighCommand` node identifier.
    pub national_high_command: CommandNodeId,
    /// Strategic command tree (excluding all on-map `FieldHq` nodes).
    pub command_tree: BTreeMap<CommandNodeId, CommandNodeSummary>,
    /// Canonical role bindings for this major power.
    pub roles: BTreeMap<RoleId, RoleBindingDef>,
}

/// Coordinate-free live command-staff topology derived from `StaticScenario` and `EntityState`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct RoleTopology {
    /// Ordered sequential staff execution waves.
    pub staff_cycle: Vec<StaffStageDef>,
    /// Per-major-power strategic command trees and role bindings.
    pub major_powers: BTreeMap<MajorPowerId, PowerRoleTopology>,
}

impl RoleTopology {
    /// Deserializes a `RoleTopology` from JSON without reflecting untrusted input in errors.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] on malformed JSON, unknown fields, or invalid
    /// wire values.
    pub fn from_json_str(raw: &str) -> Result<Self, SimError> {
        serde_json::from_str(raw).map_err(|_| {
            SimError::new(
                SimErrorCode::SerializationError,
                "failed to deserialize RoleTopology JSON",
            )
        })
    }
}

/// Scoped persistent memory bank category for LLM command staffs (`RSK-049`, `RSK-077`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum MemoryBankKind {
    /// Intelligence and fog-of-war contact memory bank.
    Intel,
    /// Strategic planning and directive memory bank.
    Strategic,
}

/// Signed-digest, faction-scoped persistent memory envelope (`RSK-049`, `RSK-077`, `CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MemoryEnvelope {
    /// Exact memory envelope schema version (`MEMORY_SCHEMA_VERSION = "1.0"`).
    pub memory_schema_version: String,
    /// Immutable faction side owning this memory bank.
    pub side_id: SideId,
    /// Major power owning this memory bank.
    pub major_power_id: MajorPowerId,
    /// Last campaign turn on which this memory envelope was updated.
    pub turn_updated: u32,
    /// Logical memory bank classification (`intel` or `strategic`).
    pub bank_kind: MemoryBankKind,
    /// Opaque UTF-8 payload bounded to `MAX_MEMORY_PAYLOAD_BYTES`.
    pub payload_utf8: String,
    /// Unprefixed lowercase 64-char hex SHA-256 over `payload_utf8.as_bytes()`.
    pub payload_digest: DigestHex,
}

/// Private raw wire representation used to enforce `deny_unknown_fields` before validation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemoryEnvelopeRaw {
    memory_schema_version: String,
    side_id: SideId,
    major_power_id: MajorPowerId,
    turn_updated: u32,
    bank_kind: MemoryBankKind,
    payload_utf8: String,
    payload_digest: DigestHex,
}

impl<'de> Deserialize<'de> for MemoryEnvelope {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw_envelope = MemoryEnvelopeRaw::deserialize(deserializer)?;
        let candidate = Self {
            memory_schema_version: raw_envelope.memory_schema_version,
            side_id: raw_envelope.side_id,
            major_power_id: raw_envelope.major_power_id,
            turn_updated: raw_envelope.turn_updated,
            bank_kind: raw_envelope.bank_kind,
            payload_utf8: raw_envelope.payload_utf8,
            payload_digest: raw_envelope.payload_digest,
        };
        candidate
            .verify()
            .map_err(|_| de::Error::custom("invalid memory envelope"))?;
        Ok(candidate)
    }
}

impl MemoryEnvelope {
    /// Computes the canonical SHA-256 [`DigestHex`] over the raw UTF-8 bytes of `payload_utf8`.
    pub fn compute_payload_digest(payload_utf8: &str) -> DigestHex {
        let digest: [u8; 32] = Sha256::digest(payload_utf8.as_bytes()).into();
        DigestHex(digest)
    }

    /// Seals an opaque UTF-8 payload into a verified v1 [`MemoryEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::PayloadTooLarge`] when `payload_utf8.len() > MAX_MEMORY_PAYLOAD_BYTES`.
    pub fn seal(
        side_id: SideId,
        major_power_id: MajorPowerId,
        turn_updated: u32,
        bank_kind: MemoryBankKind,
        payload_utf8: String,
    ) -> Result<Self, SimError> {
        if payload_utf8.len() > MAX_MEMORY_PAYLOAD_BYTES as usize {
            return Err(SimError::new(
                SimErrorCode::PayloadTooLarge,
                "memory envelope payload exceeds MAX_MEMORY_PAYLOAD_BYTES",
            ));
        }
        let payload_digest = Self::compute_payload_digest(&payload_utf8);
        Ok(Self {
            memory_schema_version: MEMORY_SCHEMA_VERSION.to_owned(),
            side_id,
            major_power_id,
            turn_updated,
            bank_kind,
            payload_utf8,
            payload_digest,
        })
    }

    /// Verifies exact schema version, byte-size cap, and raw-byte SHA-256 payload digest.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::VersionMismatch`], [`SimErrorCode::PayloadTooLarge`], or
    /// [`SimErrorCode::DigestMismatch`].
    pub fn verify(&self) -> Result<(), SimError> {
        if self.memory_schema_version != MEMORY_SCHEMA_VERSION {
            return Err(SimError::new(
                SimErrorCode::VersionMismatch,
                "memory_schema_version does not match supported version",
            ));
        }
        if self.payload_utf8.len() > MAX_MEMORY_PAYLOAD_BYTES as usize {
            return Err(SimError::new(
                SimErrorCode::PayloadTooLarge,
                "memory envelope payload exceeds MAX_MEMORY_PAYLOAD_BYTES",
            ));
        }
        if Self::compute_payload_digest(&self.payload_utf8) != self.payload_digest {
            return Err(SimError::new(
                SimErrorCode::DigestMismatch,
                "memory envelope payload digest does not match payload bytes",
            ));
        }
        Ok(())
    }

    /// Deserializes and verifies a [`MemoryEnvelope`] from JSON, preserving specific verification
    /// error codes while keeping JSON parse errors strictly non-reflecting.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`], [`SimErrorCode::VersionMismatch`],
    /// [`SimErrorCode::PayloadTooLarge`], or [`SimErrorCode::DigestMismatch`].
    pub fn from_verified_json(raw_json: &str) -> Result<Self, SimError> {
        let raw_envelope: MemoryEnvelopeRaw = serde_json::from_str(raw_json).map_err(|_| {
            SimError::new(
                SimErrorCode::SerializationError,
                "failed to deserialize MemoryEnvelope JSON",
            )
        })?;
        let candidate = Self {
            memory_schema_version: raw_envelope.memory_schema_version,
            side_id: raw_envelope.side_id,
            major_power_id: raw_envelope.major_power_id,
            turn_updated: raw_envelope.turn_updated,
            bank_kind: raw_envelope.bank_kind,
            payload_utf8: raw_envelope.payload_utf8,
            payload_digest: raw_envelope.payload_digest,
        };
        candidate.verify()?;
        Ok(candidate)
    }

    /// Re-verifies integrity and asserts ownership against a read-only [`DiplomaticStatusView`].
    ///
    /// # Errors
    ///
    /// Returns verification errors from [`Self::verify`], [`SimErrorCode::UnknownEntity`],
    /// [`SimErrorCode::ImmutableSideViolation`], or [`SimErrorCode::InvalidStateTransition`].
    pub fn verify_for_owner(
        &self,
        diplomacy: &impl DiplomaticStatusView,
        expected_power: &MajorPowerId,
        expected_bank: MemoryBankKind,
    ) -> Result<(), SimError> {
        self.verify()?;
        let expected_nation = NationId::Major {
            id: expected_power.clone(),
        };
        let status = diplomacy
            .nation_diplomatic_status(&expected_nation)
            .ok_or_else(|| {
                SimError::new(
                    SimErrorCode::UnknownEntity,
                    "expected major power does not exist in diplomatic view",
                )
            })?;
        if &self.major_power_id != expected_power || self.bank_kind != expected_bank {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "memory envelope owner major power or bank kind mismatch",
            ));
        }
        if self.side_id != status.side_id {
            return Err(SimError::new(
                SimErrorCode::ImmutableSideViolation,
                "memory envelope side_id does not match major power immutable side",
            ));
        }
        Ok(())
    }

    /// Re-verifies integrity, ownership, and `turn_updated <= state.turn_meta().turn`.
    ///
    /// # Errors
    ///
    /// Returns errors from [`Self::verify_for_owner`] or [`SimErrorCode::InvalidStateTransition`]
    /// if `turn_updated` lies in the future.
    pub fn verify_for_world(
        &self,
        state: &WorldState,
        expected_power: &MajorPowerId,
        expected_bank: MemoryBankKind,
    ) -> Result<(), SimError> {
        self.verify_for_owner(state, expected_power, expected_bank)?;
        if self.turn_updated > state.turn_meta().turn {
            return Err(SimError::new(
                SimErrorCode::InvalidStateTransition,
                "memory envelope turn_updated exceeds current world turn",
            ));
        }
        Ok(())
    }
}
