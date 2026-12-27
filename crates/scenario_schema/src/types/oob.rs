//! Unit type definitions (`UnitTypesSpec`) and Orders of Battle / Command Trees (`OobSpec`).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use super::{
    AirWingId, AttachmentId, CommandNodeId, HexCoord, MajorPowerId, MaterialMap, MinorNationId,
    NationId, ShipId, TaskForceId, TechTrackId, UnitId, UnitTypeId,
};

/// Closed v1 naval ship classification vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavalShipClass {
    /// Escort and light surface combatants (destroyers, cruisers).
    Surface,
    /// Heavy battleships and battlecruisers.
    Capital,
    /// Aircraft carriers.
    Carrier,
    /// Submarines and U-boats.
    Submarine,
    /// Amphibious and troop transports.
    Transport,
}

/// Ground unit type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundUnitTypeDef {
    /// Maximum unit strength (`> 0`).
    pub max_strength: u16,
    /// Attack factor against unarmored targets.
    pub soft_attack: u16,
    /// Attack factor against armored targets.
    pub hard_attack: u16,
    /// Armor hardness fraction in basis points (`0..=10_000`).
    pub hardness_bps: u16,
    /// Defensive combat factor.
    pub defense: u16,
    /// Movement allowance per turn (`> 0`).
    pub movement_points: u8,
    /// Reconnaissance radius in hexes.
    pub sensor_range: u8,
    /// Supply consumed per turn.
    pub supply_use: u16,
    /// Fuel consumed per turn.
    pub fuel_use: u16,
    /// Industrial Capacity build cost (`>= 0`).
    pub ic_cost: i64,
    /// Manpower build cost (`>= 0`).
    pub manpower_cost: i64,
    /// Raw material build costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub material_costs: MaterialMap,
    /// Raw material refit/reinforcement costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    /// Optional R&D technology track governing tier upgrades for this unit type.
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Naval ship type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalShipTypeDef {
    /// Maximum hull hit points (`> 0`).
    pub max_hp: u16,
    /// Surface naval gunfire rating.
    pub surface_attack: u16,
    /// Anti-aircraft defense rating.
    pub anti_air: u16,
    /// Anti-submarine warfare (ASW) rating.
    pub asw: u16,
    /// Hull armor protection rating.
    pub armor: u16,
    /// Cruising speed in knots (`> 0`).
    pub speed_knots: u8,
    /// Operational radius in hexes (`> 0`).
    pub range_hexes: u16,
    /// Naval detection radius in hexes.
    pub sensor_range: u8,
    /// Fuel consumed per turn.
    pub fuel_use: u16,
    /// Hull classification (`Surface`, `Capital`, `Carrier`, `Submarine`, `Transport`).
    pub ship_class: NavalShipClass,
    /// Amphibious lift capacity in ground-unit equivalents.
    pub amphibious_capacity: u8,
    /// Industrial Capacity build cost (`>= 0`).
    pub ic_cost: i64,
    /// Manpower build cost (`>= 0`).
    pub manpower_cost: i64,
    /// Raw material build costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub material_costs: MaterialMap,
    /// Raw material refit/repair costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    /// Optional R&D technology track governing tier upgrades for this ship type.
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Air wing type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirWingTypeDef {
    /// Maximum airframe strength (`> 0`).
    pub max_strength: u16,
    /// Air-to-air combat rating.
    pub air_attack: u16,
    /// Tactical ground-support attack rating.
    pub ground_attack: u16,
    /// Anti-shipping / naval-strike attack rating.
    pub naval_attack: u16,
    /// Strategic industrial bombing rating.
    pub strategic_bombing: u16,
    /// Defensive survivability factor.
    pub defense: u16,
    /// Mission radius in hexes (`> 0`).
    pub range_hexes: u16,
    /// Aerial reconnaissance radius in hexes.
    pub sensor_range: u8,
    /// Fuel consumed per turn.
    pub fuel_use: u16,
    /// Industrial Capacity build cost (`>= 0`).
    pub ic_cost: i64,
    /// Manpower build cost (`>= 0`).
    pub manpower_cost: i64,
    /// Raw material build costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub material_costs: MaterialMap,
    /// Raw material refit/replacement costs (non-negative; zero entries stripped).
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    /// Optional R&D technology track governing tier upgrades for this air wing type.
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Complete unit type catalog with globally unique `UnitTypeId`s across all three domains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitTypesSpec {
    /// Ground unit templates.
    #[serde(default)]
    pub ground: BTreeMap<UnitTypeId, GroundUnitTypeDef>,
    /// Naval ship templates.
    #[serde(default)]
    pub naval: BTreeMap<UnitTypeId, NavalShipTypeDef>,
    /// Air wing templates.
    #[serde(default)]
    pub air: BTreeMap<UnitTypeId, AirWingTypeDef>,
}

/// Command hierarchy node tier (`NationalHighCommand -> TheaterBranchCommand -> FieldHq`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[cfg_attr(feature = "codegen", schemars(deny_unknown_fields))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CommandNodeKind {
    /// Root strategic command node (exactly one per `MajorPower`; `parent` must be `None`).
    NationalHighCommand,
    /// Theater or service branch command (parent must be same-power `NationalHighCommand`).
    TheaterBranchCommand,
    /// On-map field headquarters (parent must be same-power `TheaterBranchCommand`).
    FieldHq {
        /// Valid owned land hex where this Field HQ is stationed.
        hex: HexCoord,
    },
}

impl<'de> Deserialize<'de> for CommandNodeKind {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        CommandNodeKindWire::deserialize(deserializer).map(Self::from)
    }
}

/// Strict empty-object marker enforcing `deny_unknown_fields` on unit-like tagged variants
/// (`serde-rs/serde#2294`).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyObject {}

/// Private deserialization wire representation for [`CommandNodeKind`] enforcing `deny_unknown_fields`
/// on `NationalHighCommand` and `TheaterBranchCommand` (`serde-rs/serde#2294`).
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum CommandNodeKindWire {
    NationalHighCommand(EmptyObject),
    TheaterBranchCommand(EmptyObject),
    FieldHq { hex: HexCoord },
}

impl From<CommandNodeKindWire> for CommandNodeKind {
    fn from(wire: CommandNodeKindWire) -> Self {
        match wire {
            CommandNodeKindWire::NationalHighCommand(EmptyObject {}) => Self::NationalHighCommand,
            CommandNodeKindWire::TheaterBranchCommand(EmptyObject {}) => Self::TheaterBranchCommand,
            CommandNodeKindWire::FieldHq { hex } => Self::FieldHq { hex },
        }
    }
}

/// Command node definition owned strictly by a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandNodeDef {
    /// Owning major power (`MinorNation` command trees are forbidden per `CINV-6`).
    pub major_power_id: MajorPowerId,
    /// Parent command node within the same `major_power_id` (`None` only for `NationalHighCommand`).
    #[serde(default)]
    pub parent: Option<CommandNodeId>,
    /// Hierarchy tier and optional on-map position for `FieldHq`.
    pub kind: CommandNodeKind,
}

/// Active turn-0 ground unit placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundUnitPlacement {
    /// Must reference a template in `UnitTypesSpec::ground`.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or pre-aligned minor nation.
    pub owner_nation: NationId,
    /// Active `TheaterBranchCommand` or `FieldHq` owned by the controlling major power.
    pub command_node_id: CommandNodeId,
    /// Starting land hex (at most 1 primary ground unit per hex per `CINV-6`).
    pub hex: HexCoord,
    /// Starting strength in basis points (`1..=10_000`).
    pub strength_bps: u16,
    /// Starting combat experience in basis points (`0..=10_000`).
    pub experience_bps: u16,
}

/// Active turn-0 ship stationed in a land port hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortShipPlacement {
    /// Must reference a template in `UnitTypesSpec::naval`.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or pre-aligned minor nation.
    pub owner_nation: NationId,
    /// Active `TheaterBranchCommand` or `FieldHq` owned by the controlling major power.
    pub command_node_id: CommandNodeId,
    /// Starting land hex with `port_level > 0`.
    pub port_hex: HexCoord,
    /// Starting hull hit points in basis points (`1..=10_000`).
    pub hp_bps: u16,
}

/// Individual ship entry inside a naval [`TaskForcePlacement`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalShipPlacement {
    /// Must reference a template in `UnitTypesSpec::naval`.
    pub unit_type_id: UnitTypeId,
    /// Starting hull hit points in basis points (`1..=10_000`).
    pub hp_bps: u16,
}

/// Active turn-0 naval task force deployed on a sea hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskForcePlacement {
    /// Owning major power or pre-aligned minor nation.
    pub owner_nation: NationId,
    /// Active `TheaterBranchCommand` or `FieldHq` owned by the controlling major power.
    pub command_node_id: CommandNodeId,
    /// Starting `Ocean` or `Coastal` sea hex (no opposing-side overlap at turn 0 per `REV-096`).
    pub sea_hex: HexCoord,
    /// Non-empty ship roster (`ShipId`s globally unique across `port_ships` and `task_forces`).
    pub ships: BTreeMap<ShipId, NavalShipPlacement>,
}

/// Active turn-0 air wing stationed on a land airfield hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirWingPlacement {
    /// Must reference a template in `UnitTypesSpec::air`.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or pre-aligned minor nation.
    pub owner_nation: NationId,
    /// Active `TheaterBranchCommand` or `FieldHq` owned by the controlling major power.
    pub command_node_id: CommandNodeId,
    /// Starting land hex with `airfield_level > 0`.
    pub airfield_hex: HexCoord,
    /// Starting strength in basis points (`1..=10_000`).
    pub strength_bps: u16,
}

/// Fixed hex fortification / AA / coastal-battery attachment owned by a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedAttachmentPlacement {
    /// Unique attachment identifier (list canonically sorted by `id`).
    pub id: AttachmentId,
    /// Owning major power in `FactionsSpec::major_powers`.
    pub owner_power: MajorPowerId,
    /// Owned land hex (`coastal_battery > 0` requires adjacency to at least one sea hex).
    pub hex: HexCoord,
    /// Additional fortification level bonus.
    pub fort_bonus: u8,
    /// Anti-aircraft (AA) defense rating.
    pub aa_rating: u16,
    /// Coastal artillery rating against amphibious/naval targets.
    pub coastal_battery: u16,
}

/// Unit template and hex for minor mobilization or event-driven unit spawning.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobilizationUnitDef {
    /// Unit template in `UnitTypesSpec` (ground, naval, or air).
    pub unit_type_id: UnitTypeId,
    /// Domain-matching spawn hex (land, port, or airfield).
    pub hex: HexCoord,
}

/// Complete Orders of Battle and command-tree specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OobSpec {
    /// Validated acyclic 3-tier command hierarchy across all `MajorPower`s.
    pub command_nodes: BTreeMap<CommandNodeId, CommandNodeDef>,
    /// Active turn-0 ground units (at most 1 per hex).
    #[serde(default)]
    pub ground_units: BTreeMap<UnitId, GroundUnitPlacement>,
    /// Active turn-0 ships stationed in ports (`ShipId` disjoint from `task_forces`).
    #[serde(default)]
    pub port_ships: BTreeMap<ShipId, PortShipPlacement>,
    /// Active turn-0 naval task forces deployed at sea.
    #[serde(default)]
    pub task_forces: BTreeMap<TaskForceId, TaskForcePlacement>,
    /// Active turn-0 air wings stationed at airfields.
    #[serde(default)]
    pub air_wings: BTreeMap<AirWingId, AirWingPlacement>,
    /// Fixed attachments canonically sorted by `id` with duplicates rejected.
    #[serde(default)]
    pub fixed_attachments: Vec<FixedAttachmentPlacement>,
    /// Mobilization rosters for unaligned or `spawnable_midgame` minors (sorted by `(y, x, unit_type_id)`, empty lists stripped).
    #[serde(default)]
    pub minor_mobilization_forces: BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>,
}
