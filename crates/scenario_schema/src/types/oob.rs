//! Unit type definitions (`UnitTypesSpec`) and Orders of Battle / Command Trees (`OobSpec`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{
    AirWingId, AttachmentId, CommandNodeId, HexCoord, MajorPowerId, MaterialMap, MinorNationId,
    NationId, ShipId, TaskForceId, TechTrackId, UnitId, UnitTypeId,
};

/// Closed v1 naval ship classification vocabulary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavalShipClass {
    Surface,
    Capital,
    Carrier,
    Submarine,
    Transport,
}

/// Ground unit type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundUnitTypeDef {
    pub max_strength: u16,
    pub soft_attack: u16,
    pub hard_attack: u16,
    pub hardness_bps: u16,
    pub defense: u16,
    pub movement_points: u8,
    pub sensor_range: u8,
    pub supply_use: u16,
    pub fuel_use: u16,
    pub ic_cost: i64,
    pub manpower_cost: i64,
    #[serde(default)]
    pub material_costs: MaterialMap,
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Naval ship type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalShipTypeDef {
    pub max_hp: u16,
    pub surface_attack: u16,
    pub anti_air: u16,
    pub asw: u16,
    pub armor: u16,
    pub speed_knots: u8,
    pub range_hexes: u16,
    pub sensor_range: u8,
    pub fuel_use: u16,
    pub ship_class: NavalShipClass,
    pub amphibious_capacity: u8,
    pub ic_cost: i64,
    pub manpower_cost: i64,
    #[serde(default)]
    pub material_costs: MaterialMap,
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Air wing type template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirWingTypeDef {
    pub max_strength: u16,
    pub air_attack: u16,
    pub ground_attack: u16,
    pub naval_attack: u16,
    pub strategic_bombing: u16,
    pub defense: u16,
    pub range_hexes: u16,
    pub sensor_range: u8,
    pub fuel_use: u16,
    pub ic_cost: i64,
    pub manpower_cost: i64,
    #[serde(default)]
    pub material_costs: MaterialMap,
    #[serde(default)]
    pub refit_material_costs: MaterialMap,
    #[serde(default)]
    pub tech_track: Option<TechTrackId>,
}

/// Complete unit type catalog with globally unique `UnitTypeId`s across all three domains.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitTypesSpec {
    #[serde(default)]
    pub ground: BTreeMap<UnitTypeId, GroundUnitTypeDef>,
    #[serde(default)]
    pub naval: BTreeMap<UnitTypeId, NavalShipTypeDef>,
    #[serde(default)]
    pub air: BTreeMap<UnitTypeId, AirWingTypeDef>,
}

/// Command hierarchy node tier (`NationalHighCommand -> TheaterBranchCommand -> FieldHq`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CommandNodeKind {
    NationalHighCommand,
    TheaterBranchCommand,
    FieldHq { hex: HexCoord },
}

/// Command node definition owned strictly by a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandNodeDef {
    pub major_power_id: MajorPowerId,
    #[serde(default)]
    pub parent: Option<CommandNodeId>,
    pub kind: CommandNodeKind,
}

/// Active turn-0 ground unit placement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundUnitPlacement {
    pub unit_type_id: UnitTypeId,
    pub owner_nation: NationId,
    pub command_node_id: CommandNodeId,
    pub hex: HexCoord,
    pub strength_bps: u16,
    pub experience_bps: u16,
}

/// Active turn-0 ship stationed in a land port hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortShipPlacement {
    pub unit_type_id: UnitTypeId,
    pub owner_nation: NationId,
    pub command_node_id: CommandNodeId,
    pub port_hex: HexCoord,
    pub hp_bps: u16,
}

/// Individual ship entry inside a naval [`TaskForcePlacement`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalShipPlacement {
    pub unit_type_id: UnitTypeId,
    pub hp_bps: u16,
}

/// Active turn-0 naval task force deployed on a sea hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskForcePlacement {
    pub owner_nation: NationId,
    pub command_node_id: CommandNodeId,
    pub sea_hex: HexCoord,
    pub ships: BTreeMap<ShipId, NavalShipPlacement>,
}

/// Active turn-0 air wing stationed on a land airfield hex.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirWingPlacement {
    pub unit_type_id: UnitTypeId,
    pub owner_nation: NationId,
    pub command_node_id: CommandNodeId,
    pub airfield_hex: HexCoord,
    pub strength_bps: u16,
}

/// Fixed hex fortification / AA / coastal-battery attachment owned by a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedAttachmentPlacement {
    pub id: AttachmentId,
    pub owner_power: MajorPowerId,
    pub hex: HexCoord,
    pub fort_bonus: u8,
    pub aa_rating: u16,
    pub coastal_battery: u16,
}

/// Unit template and hex for minor mobilization or event-driven unit spawning.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobilizationUnitDef {
    pub unit_type_id: UnitTypeId,
    pub hex: HexCoord,
}

/// Complete Orders of Battle and command-tree specification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OobSpec {
    pub command_nodes: BTreeMap<CommandNodeId, CommandNodeDef>,
    #[serde(default)]
    pub ground_units: BTreeMap<UnitId, GroundUnitPlacement>,
    #[serde(default)]
    pub port_ships: BTreeMap<ShipId, PortShipPlacement>,
    #[serde(default)]
    pub task_forces: BTreeMap<TaskForceId, TaskForcePlacement>,
    #[serde(default)]
    pub air_wings: BTreeMap<AirWingId, AirWingPlacement>,
    #[serde(default)]
    pub fixed_attachments: Vec<FixedAttachmentPlacement>,
    #[serde(default)]
    pub minor_mobilization_forces: BTreeMap<MinorNationId, Vec<MobilizationUnitDef>>,
}
