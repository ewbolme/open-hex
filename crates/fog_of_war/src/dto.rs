//! Strict allowlist wire DTOs, redacted spotted entity projections, viewport-bounded `RenderSlice`,
//! unmasked `ObserverView`, and filtered event/combat logs (`CINV-2`, `CINV-8`, `RSK-069`,
//! `RSK-076`, `RSK-122`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sim_core::{
    ActiveAirDirectiveKind, AirWingId, AttachmentId, CommandNodeId, CommandNodeState,
    CommandableEntityRef, ConvoyMissionAssignment, ConvoyRouteId, DiplomaticStatusView, EventId,
    HexCoord, HexId, HexRect, InitialAlignment, MajorPowerId, MaterialId, MinorNationId,
    NationDiplomaticStatus, NationId, PlayableSide, SafeI64, SeaZoneId, ShipId, SideId,
    StaticScenario, TaskForceId, TechTrackId, TerrainType, UnitId, UnitTypeId, VeterancyTier,
    WeatherState, WeatherZoneId,
};

use crate::error::{FowError, FowErrorCode};
use crate::visibility::{HexVisibility, hex_id_to_coord};

/// Validates strictly ascending unique `hex_id` ordering across a slice of [`FowHexView`] entries.
fn validate_strictly_ascending_hex_ids(hexes: &[FowHexView]) -> Result<(), FowError> {
    let mut previous_hex_id: Option<HexId> = None;
    for entry in hexes {
        if let Some(previous) = previous_hex_id
            && entry.hex_id <= previous
        {
            return Err(FowError::new(
                FowErrorCode::SerializationError,
                "hex views must be sorted in strictly ascending unique hex_id order",
            ));
        }
        previous_hex_id = Some(entry.hex_id);
    }
    Ok(())
}

/// Validates non-zero map dimensions, strictly ascending unique `hex_id` ordering, bounds, and
/// `coord` consistency for full-map wire views (`FowView` and `ObserverView`).
fn validate_full_map_hexes(
    map_width: u16,
    map_height: u16,
    hexes: &[FowHexView],
) -> Result<(), FowError> {
    if map_width == 0 || map_height == 0 {
        return Err(FowError::new(
            FowErrorCode::SerializationError,
            "map dimensions must be non-zero",
        ));
    }
    validate_strictly_ascending_hex_ids(hexes)?;
    for entry in hexes {
        let Some(expected_coord) = hex_id_to_coord(map_width, map_height, entry.hex_id) else {
            return Err(FowError::new(
                FowErrorCode::SerializationError,
                "hex view hex_id exceeds map bounds",
            ));
        };
        if entry.coord != expected_coord {
            return Err(FowError::new(
                FowErrorCode::SerializationError,
                "hex view coord does not match hex_id",
            ));
        }
    }
    Ok(())
}

/// Friendly ground unit spatial location projected into allowlist wire views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroundUnitLocationView {
    /// Deployed on an in-bounds land hex coordinate.
    LandHex {
        /// Occupied land hex coordinate.
        coord: HexCoord,
    },
    /// Embarked aboard an active friendly naval task force.
    Embarked {
        /// Carrying naval task force identifier.
        task_force_id: TaskForceId,
    },
}

/// Active air wing directive projected into detailed friendly or observer views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ActiveAirDirectiveView {
    /// Active air directive kind.
    pub directive: ActiveAirDirectiveKind,
    /// Target center hex coordinate.
    pub target_hex: HexCoord,
    /// Operational mission radius in hexes.
    pub radius_hexes: u8,
}

/// Detailed view of an individual ship operating inside a friendly or observer task force.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DetailedShipView {
    /// Unique ship identifier.
    pub ship_id: ShipId,
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Preserved original owning nation of this ship.
    pub owner_nation: NationId,
    /// Active hull hit points in basis points.
    pub hp_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy_xp: u32,
    /// Discrete veterancy tier band.
    pub veterancy_tier: VeterancyTier,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Detailed allowlist view of a friendly or observer ground combat unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DetailedGroundUnitView {
    /// Unique ground unit identifier.
    pub unit_id: UnitId,
    /// Ground unit template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the unit.
    pub owner_nation: NationId,
    /// Assigned operational command node identifier.
    pub command_node_id: CommandNodeId,
    /// Land coordinate or carrying task force custody.
    pub location: GroundUnitLocationView,
    /// Active combat strength in basis points.
    pub strength_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy_xp: u32,
    /// Discrete veterancy tier band.
    pub veterancy_tier: VeterancyTier,
    /// Current entrenchment level.
    pub entrenchment: u8,
    /// Remaining movement points this turn.
    pub movement_points_remaining: u8,
    /// Whether this unit has acted this turn.
    pub has_acted: bool,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Detailed allowlist view of a friendly or observer ship stationed in a land port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DetailedPortShipView {
    /// Unique ship identifier.
    pub ship_id: ShipId,
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the ship.
    pub owner_nation: NationId,
    /// Assigned operational command node identifier.
    pub command_node_id: CommandNodeId,
    /// Port hex coordinate where the ship is stationed.
    pub port_hex: HexCoord,
    /// Active hull hit points in basis points.
    pub hp_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy_xp: u32,
    /// Discrete veterancy tier band.
    pub veterancy_tier: VeterancyTier,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Detailed allowlist view of a friendly or observer sea-deployed naval task force.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DetailedTaskForceView {
    /// Unique task force identifier.
    pub task_force_id: TaskForceId,
    /// Owning nation of the task force.
    pub owner_nation: NationId,
    /// Assigned operational command node identifier.
    pub command_node_id: CommandNodeId,
    /// Current sea hex coordinate.
    pub sea_hex: HexCoord,
    /// Ships operating inside this task force, sorted ascending by `ship_id`.
    pub ships: Vec<DetailedShipView>,
    /// Ground units currently embarked aboard this task force.
    pub embarked_ground_units: BTreeSet<UnitId>,
    /// Optional active convoy escort or raid mission.
    pub convoy_mission: Option<ConvoyMissionAssignment>,
    /// Remaining naval movement points this turn.
    pub movement_points_remaining: u8,
    /// Whether this task force has acted this turn.
    pub has_acted: bool,
}

/// Detailed allowlist view of a friendly or observer air wing stationed at an airfield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct DetailedAirWingView {
    /// Unique air wing identifier.
    pub air_wing_id: AirWingId,
    /// Air wing template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the air wing.
    pub owner_nation: NationId,
    /// Assigned operational command node identifier.
    pub command_node_id: CommandNodeId,
    /// Airfield hex coordinate where the air wing is based.
    pub airfield_hex: HexCoord,
    /// Active airframe strength in basis points.
    pub strength_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy_xp: u32,
    /// Discrete veterancy tier band.
    pub veterancy_tier: VeterancyTier,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
    /// Optional active operational air directive.
    pub directive: Option<ActiveAirDirectiveView>,
    /// Whether this air wing has acted this turn.
    pub has_acted: bool,
}

/// Detailed allowlist view of an on-map friendly or observer `FieldHq`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FieldHqView {
    /// Field HQ command node identifier.
    pub command_node_id: CommandNodeId,
    /// Owning major power identifier.
    pub major_power_id: MajorPowerId,
    /// Parent `TheaterBranchCommand` node identifier.
    pub parent: CommandNodeId,
    /// On-map land hex coordinate.
    pub hex: HexCoord,
}

/// Allowlist view of an active fixed fortification, AA, or coastal-battery attachment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FixedAttachmentView {
    /// Unique fixed attachment identifier.
    pub id: AttachmentId,
    /// Owning major power identifier.
    pub owner_power: MajorPowerId,
    /// Land hex coordinate where this attachment is installed.
    pub hex: HexCoord,
    /// Additional fortification bonus.
    pub fort_bonus: u8,
    /// Anti-aircraft defense rating.
    pub aa_rating: u16,
    /// Coastal artillery battery rating.
    pub coastal_battery: u16,
}

/// Redacted summary of an individual non-friendly ship inside a spotted task force.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedShipSummaryView {
    /// Unique ship identifier.
    pub ship_id: ShipId,
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of this ship.
    pub owner_nation: NationId,
    /// Observed hull hit points in basis points.
    pub hp_bps: u16,
}

/// Redacted allowlist view of a spotted non-friendly land ground unit (`CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedGroundUnitView {
    /// Unique ground unit identifier.
    pub unit_id: UnitId,
    /// Ground unit template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the spotted unit.
    pub owner_nation: NationId,
    /// Observed land hex coordinate.
    pub hex: HexCoord,
    /// Observed combat strength in basis points.
    pub strength_bps: u16,
    /// Observed entrenchment level.
    pub entrenchment: u8,
}

/// Redacted allowlist view of a spotted non-friendly ship stationed in port (`CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedPortShipView {
    /// Unique ship identifier.
    pub ship_id: ShipId,
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the ship.
    pub owner_nation: NationId,
    /// Observed port hex coordinate.
    pub port_hex: HexCoord,
    /// Observed hull hit points in basis points.
    pub hp_bps: u16,
}

/// Redacted allowlist view of a spotted non-friendly sea task force (excludes cargo and mission).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedTaskForceView {
    /// Unique task force identifier.
    pub task_force_id: TaskForceId,
    /// Owning nation of the task force.
    pub owner_nation: NationId,
    /// Observed sea hex coordinate.
    pub sea_hex: HexCoord,
    /// Total count of observed ships inside this task force.
    pub ship_count: u16,
    /// Observed ship summaries sorted ascending by `ship_id`.
    pub ships: Vec<SpottedShipSummaryView>,
}

/// Redacted allowlist view of a spotted non-friendly air wing (excludes directive and tech tier).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedAirWingView {
    /// Unique air wing identifier.
    pub air_wing_id: AirWingId,
    /// Air wing template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning nation of the air wing.
    pub owner_nation: NationId,
    /// Observed airfield hex coordinate.
    pub airfield_hex: HexCoord,
    /// Observed airframe strength in basis points.
    pub strength_bps: u16,
}

/// Redacted allowlist view of a spotted non-friendly on-map `FieldHq` (excludes parent hierarchy).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct SpottedFieldHqView {
    /// Field HQ command node identifier.
    pub command_node_id: CommandNodeId,
    /// Owning major power identifier.
    pub major_power_id: MajorPowerId,
    /// Observed land hex coordinate.
    pub hex: HexCoord,
}

/// Allowlist view of active close air support and coastal shore bombardment modifiers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CombatSupportView {
    /// Target land hex coordinate receiving combat support.
    pub target_hex: HexCoord,
    /// Attacking playable side receiving support.
    pub attacker_side: PlayableSide,
    /// Additive CAS attack bonus in basis points.
    pub cas_attack_bonus_bps: i32,
    /// Defender penalty from CAS in basis points.
    pub cas_defense_penalty_bps: i32,
    /// Additive shore-bombardment attack bonus in basis points.
    pub shore_bombardment_attack_bonus_bps: i32,
    /// Defender penalty from shore bombardment in basis points.
    pub shore_bombardment_defense_penalty_bps: i32,
    /// Supporting active air wings on `attacker_side`.
    pub supporting_air_wings: BTreeSet<AirWingId>,
    /// Supporting active naval task forces on `attacker_side`.
    pub supporting_task_forces: BTreeSet<TaskForceId>,
}

/// Public and own-side-gated diplomatic status view for a major power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MajorPowerPublicView {
    /// Immutable playable side identifier.
    pub side_id: SideId,
    /// Public belligerent war status.
    pub belligerent: bool,
    /// Public capitulation status.
    pub capitulated: bool,
    /// Public land capital hex coordinate.
    pub capital_hex: HexCoord,
    /// National morale in basis points (populated strictly for own side or observer).
    pub morale_bps: Option<u16>,
    /// Industrial mobilization in basis points (populated strictly for own side or observer).
    pub mobilization_bps: Option<u16>,
}

/// Public and own-side-gated diplomatic status view for a minor nation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct MinorNationPublicView {
    /// Current faction side identifier.
    pub side_id: SideId,
    /// Controlling major power once aligned, or `None`.
    pub controlling_major_power: Option<MajorPowerId>,
    /// Default command node once aligned (populated strictly for own side or observer).
    pub default_command_node_id: Option<CommandNodeId>,
    /// Public belligerent war status.
    pub belligerent: bool,
    /// Public capitulation status.
    pub capitulated: bool,
    /// Public mid-game spawn status.
    pub spawned: bool,
    /// Optional diplomatic alignment lean.
    pub alignment: Option<InitialAlignment>,
    /// Public land capital hex coordinate.
    pub capital_hex: HexCoord,
    /// National morale in basis points (populated strictly for own side or observer).
    pub morale_bps: Option<u16>,
    /// Industrial mobilization in basis points (populated strictly for own side or observer).
    pub mobilization_bps: Option<u16>,
}

/// Allowlist diplomatic status projection excluding `fired_one_shot_events` and `decision_flags`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FowDiplomacyView {
    /// Per-major-power public and own-side-gated statuses.
    pub major_powers: BTreeMap<MajorPowerId, MajorPowerPublicView>,
    /// Per-minor-nation public and own-side-gated statuses.
    pub minor_nations: BTreeMap<MinorNationId, MinorNationPublicView>,
    /// Pending interactive decisions filtered strictly to own side (or all sides for observer).
    pub pending_decisions: BTreeMap<EventId, MajorPowerId>,
}

/// Own-side or observer economy stockpiles for a single major power (53-bit JSON-safe integers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct PowerEconomyView {
    /// Zero-stripped raw material stockpiles wrapped in [`SafeI64`].
    pub materials: BTreeMap<MaterialId, SafeI64>,
    /// Non-negative fuel stockpile wrapped in [`SafeI64`].
    pub fuel: SafeI64,
    /// Non-negative manpower reserve wrapped in [`SafeI64`].
    pub manpower: SafeI64,
    /// Available industrial capacity for the current turn wrapped in [`SafeI64`].
    pub available_ic: SafeI64,
    /// Last turn's industrial capacity headroom in basis points.
    pub last_ic_headroom_bps: u16,
}

/// Own-side or observer queued production order using coordinates and [`SafeI64`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ProductionQueueItemView {
    /// Unit template being produced.
    pub unit_type_id: UnitTypeId,
    /// Target deployment hex coordinate.
    pub target_hex: HexCoord,
    /// Assigned operational command node identifier.
    pub command_node_id: CommandNodeId,
    /// Nation that will own the completed unit.
    pub owner_nation: NationId,
    /// Remaining industrial capacity needed wrapped in [`SafeI64`].
    pub remaining_ic: SafeI64,
    /// Total industrial capacity cost wrapped in [`SafeI64`].
    pub total_ic: SafeI64,
}

/// Own-side or observer economy, hardware tech, production queues, and convoy interdiction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FowEconomyView {
    /// Stockpiles filtered strictly to own-side major powers (or all powers for observer).
    pub stockpiles: BTreeMap<MajorPowerId, PowerEconomyView>,
    /// Unlocked tech tiers filtered strictly to own-side major powers.
    pub unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>,
    /// Accumulated research IC progress filtered strictly to own-side major powers.
    pub tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, SafeI64>>,
    /// Production queues filtered strictly to own-side major powers.
    pub production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItemView>>,
    /// Convoy interdiction basis points filtered to routes whose sender is on `viewing_side`.
    pub convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>,
}

/// Allowlist dynamic hex view included sparsely when visible or owned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FowHexView {
    /// Row-major dense hex identifier.
    pub hex_id: HexId,
    /// 2D flat-top `odd-q` hex coordinate.
    pub coord: HexCoord,
    /// Viewing-side effective visibility state.
    pub visibility: HexVisibility,
    /// Public controlling nation, if owned.
    pub owner: Option<NationId>,
    /// Supply level populated strictly on own active nation land hexes (or observer).
    pub supply_level: Option<u16>,
    /// Infrastructure damage populated on own active or visible hexes.
    pub infra_damage: Option<u16>,
    /// Air interdiction populated on own active or visible hexes.
    pub air_interdiction: Option<u16>,
    /// Fortification level populated on own active or visible hexes.
    pub fort_level: Option<u8>,
    /// Civilian factory count populated on own active or visible hexes.
    pub civilian_factories: Option<u16>,
    /// Military factory count populated on own active or visible hexes.
    pub military_factories: Option<u16>,
    /// Mine development status populated on own active or visible hexes.
    pub mine_developed: Option<bool>,
}

/// Full-map allowlist Fog-of-War projection for a single valid viewing side (`CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FowView {
    /// Viewing faction side identifier.
    pub viewing_side: SideId,
    /// Current 1-based campaign turn number.
    pub turn: u32,
    /// Currently active playable side.
    pub active_side: PlayableSide,
    /// Currently active major power.
    pub active_power: MajorPowerId,
    /// Permanent campaign victor once victory has been declared.
    pub victor: Option<PlayableSide>,
    /// Viewing-side monotonic state revision stamp.
    pub state_revision: u32,
    /// Map width in hex columns.
    pub map_width: u16,
    /// Map height in hex rows.
    pub map_height: u16,
    /// Public live weather state per weather zone.
    pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
    /// Public and own-side-gated diplomatic state.
    pub diplomacy: FowDiplomacyView,
    /// Own-side economy, tech, queues, and convoy interdiction state.
    pub economy: FowEconomyView,
    /// Active combat support strictly when `attacker_side` matches `viewing_side`.
    pub combat_support: Option<CombatSupportView>,
    /// Sparse hex views sorted ascending by `hex_id` (visible or owned hexes only).
    pub hexes: Vec<FowHexView>,
    /// Friendly active command hierarchy nodes.
    pub friendly_command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    /// Friendly active ground units (land and embarked).
    pub friendly_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    /// Friendly active port ships.
    pub friendly_port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    /// Friendly active naval task forces.
    pub friendly_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    /// Friendly active air wings.
    pub friendly_air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
    /// Friendly active fixed hex attachments.
    pub friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
    /// Spotted non-friendly land ground units (redacted; embarked excluded).
    pub spotted_ground_units: BTreeMap<UnitId, SpottedGroundUnitView>,
    /// Spotted non-friendly port ships (redacted).
    pub spotted_port_ships: BTreeMap<ShipId, SpottedPortShipView>,
    /// Spotted non-friendly naval task forces (redacted).
    pub spotted_task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>,
    /// Spotted non-friendly air wings (redacted).
    pub spotted_air_wings: BTreeMap<AirWingId, SpottedAirWingView>,
    /// Spotted non-friendly on-map Field HQs (redacted).
    pub spotted_field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>,
    /// Spotted non-friendly fixed hex attachments.
    pub spotted_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

impl DiplomaticStatusView for FowView {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        match nation {
            NationId::Major { id } => {
                let power = self.diplomacy.major_powers.get(id)?;
                Some(NationDiplomaticStatus {
                    side_id: power.side_id.clone(),
                    belligerent: power.belligerent,
                    capitulated: power.capitulated,
                    spawned: true,
                    controlling_major_power: Some(id.clone()),
                })
            }
            NationId::Minor { id } => {
                let minor = self.diplomacy.minor_nations.get(id)?;
                Some(NationDiplomaticStatus {
                    side_id: minor.side_id.clone(),
                    belligerent: minor.belligerent,
                    capitulated: minor.capitulated,
                    spawned: minor.spawned,
                    controlling_major_power: minor.controlling_major_power.clone(),
                })
            }
        }
    }
}

impl FowView {
    /// Looks up the sparse [`FowHexView`] for `hex_id`, returning `None` when out of bounds or omitted.
    pub fn hex_view(&self, hex_id: HexId) -> Option<&FowHexView> {
        let _ = hex_id_to_coord(self.map_width, self.map_height, hex_id)?;
        let index = self
            .hexes
            .binary_search_by_key(&hex_id, |entry| entry.hex_id)
            .ok()?;
        self.hexes.get(index)
    }

    /// Resolves the [`HexVisibility`] of `hex_id`, returning [`HexVisibility::Unseen`] when omitted or out of bounds.
    pub fn hex_visibility(&self, hex_id: HexId) -> HexVisibility {
        self.hex_view(hex_id)
            .map_or(HexVisibility::Unseen, |entry| entry.visibility)
    }

    /// Returns `true` iff `hex_id` is in bounds and effectively visible (`Transient` or `Persistent`).
    pub fn is_hex_visible(&self, hex_id: HexId) -> bool {
        self.hex_visibility(hex_id).is_visible()
    }

    /// Resolves the public owning [`NationId`] of `hex_id`, or `None` when unowned or out of bounds.
    pub fn hex_owner(&self, hex_id: HexId) -> Option<&NationId> {
        self.hex_view(hex_id).and_then(|entry| entry.owner.as_ref())
    }

    /// Returns the land-deployed friendly ground unit at `hex_id` (ignoring `Embarked`), or `None`.
    pub fn friendly_ground_unit_at(&self, hex_id: HexId) -> Option<&DetailedGroundUnitView> {
        let coord = hex_id_to_coord(self.map_width, self.map_height, hex_id)?;
        self.friendly_ground_units.values().find(|unit| {
            matches!(
                unit.location,
                GroundUnitLocationView::LandHex { coord: unit_coord } if unit_coord == coord
            )
        })
    }

    /// Counts friendly port ships stationed at `hex_id`, returning `0` when out of bounds or `map_width == 0`.
    pub fn friendly_port_ship_count(&self, hex_id: HexId) -> u16 {
        let Some(coord) = hex_id_to_coord(self.map_width, self.map_height, hex_id) else {
            return 0;
        };
        let mut count = 0_u16;
        for ship in self.friendly_port_ships.values() {
            if ship.port_hex == coord {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// Counts friendly air wings stationed at `hex_id`, returning `0` when out of bounds or `map_width == 0`.
    pub fn friendly_air_wing_count(&self, hex_id: HexId) -> u16 {
        let Some(coord) = hex_id_to_coord(self.map_width, self.map_height, hex_id) else {
            return 0;
        };
        let mut count = 0_u16;
        for air_wing in self.friendly_air_wings.values() {
            if air_wing.airfield_hex == coord {
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// Evaluates whether `hex_id` lies in a spotted hostile enemy Zone of Control for `moving_power`
    /// using pair-wise `belligerent == true` hostility (`RSK-121`).
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::OutOfBounds`] or [`crate::FowErrorCode::UnknownPower`] when
    /// `hex_id` lies outside `scenario` bounds or `moving_power` does not exist.
    pub fn is_hex_in_spotted_enemy_zoc(
        &self,
        scenario: &StaticScenario,
        hex_id: HexId,
        moving_power: &MajorPowerId,
    ) -> Result<bool, FowError> {
        if scenario.static_hex(hex_id).is_err() {
            return Err(FowError::new(
                FowErrorCode::OutOfBounds,
                "hex identifier lies outside scenario map bounds",
            ));
        }
        if !self.diplomacy.major_powers.contains_key(moving_power) {
            return Err(FowError::new(
                FowErrorCode::UnknownPower,
                "moving major power does not exist in view",
            ));
        }
        scenario
            .is_in_enemy_zoc(hex_id, |neighbor_hex| {
                let Ok(neighbor_coord) = scenario.hex_coord(neighbor_hex) else {
                    return false;
                };
                self.spotted_ground_units.values().any(|unit| {
                    unit.hex == neighbor_coord
                        && sim_core::can_attack_or_raid(self, moving_power, &unit.owner_nation)
                            .unwrap_or(false)
                })
            })
            .map_err(|_| {
                FowError::new(
                    FowErrorCode::OutOfBounds,
                    "hex identifier lies outside scenario map bounds",
                )
            })
    }

    /// Deserializes and structurally validates a [`FowView`] from JSON without reflecting input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON, unknown fields, zero
    /// map dimensions, non-ascending/duplicate `hex_id`, out-of-bounds `hex_id`, or `coord` mismatch.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        let parsed: Self = serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize FowView JSON",
            )
        })?;
        validate_full_map_hexes(parsed.map_width, parsed.map_height, &parsed.hexes)?;
        Ok(parsed)
    }
}

/// Compile-time map-frozen composite [`FowView`] used for Stage 2 strategic validation (`CINV-4`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stage2ValidationView(FowView);

impl Stage2ValidationView {
    /// Crate-private constructor wrapping a Stage 2 composite [`FowView`].
    pub(crate) fn new(view: FowView) -> Self {
        Self(view)
    }

    /// Crate-private mutable accessor used by `FowSession` to sync Stage 2 updates.
    pub(crate) fn as_fow_view_mut(&mut self) -> &mut FowView {
        &mut self.0
    }

    /// Returns the underlying composite [`FowView`] (live economy/diplomacy/own hexes, frozen vision).
    pub fn as_fow_view(&self) -> &FowView {
        &self.0
    }

    /// Returns the live match victor (`self.0.victor`).
    pub fn live_victor(&self) -> Option<PlayableSide> {
        self.0.victor
    }
}

impl DiplomaticStatusView for Stage2ValidationView {
    fn nation_diplomatic_status(&self, nation: &NationId) -> Option<NationDiplomaticStatus> {
        self.0.nation_diplomatic_status(nation)
    }
}

/// Dynamically AO-bounded Fog-of-War projection scoped to one theater command subtree (`RSK-081`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TheaterFowSlice {
    /// Viewing faction side identifier.
    pub viewing_side: SideId,
    /// Major power owning `theater_node_id`.
    pub major_power_id: MajorPowerId,
    /// Target `TheaterBranchCommand` command node identifier.
    pub theater_node_id: CommandNodeId,
    /// Current 1-based campaign turn number.
    pub turn: u32,
    /// Currently active playable side.
    pub active_side: PlayableSide,
    /// Currently active major power.
    pub active_power: MajorPowerId,
    /// Permanent campaign victor once victory has been declared.
    pub victor: Option<PlayableSide>,
    /// Viewing-side monotonic state revision stamp.
    pub state_revision: u32,
    /// Bounding rectangle of the derived dynamic Area of Operations (`None` when zero anchors exist).
    pub ao_bounds: Option<HexRect>,
    /// Live weather state for weather zones intersecting `hexes`.
    pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
    /// Public and own-side-gated diplomatic state.
    pub diplomacy: FowDiplomacyView,
    /// Theater command node plus its direct active child `FieldHq`s.
    pub subtree_command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    /// Active friendly ground units attached to `subtree_command_nodes`.
    pub subtree_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    /// Active friendly port ships attached to `subtree_command_nodes`.
    pub subtree_port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    /// Active friendly naval task forces attached to `subtree_command_nodes`.
    pub subtree_task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    /// Active friendly air wings attached to `subtree_command_nodes`.
    pub subtree_air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
    /// Non-subtree friendly land-deployed ground units inside the derived AO.
    pub allied_in_ao_ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    /// Active friendly fixed attachments inside the derived AO.
    pub friendly_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
    /// Sparse hex views inside the derived AO sorted ascending by `hex_id`.
    pub hexes: Vec<FowHexView>,
    /// Spotted non-friendly land ground units inside the derived AO.
    pub spotted_ground_units: BTreeMap<UnitId, SpottedGroundUnitView>,
    /// Spotted non-friendly port ships inside the derived AO.
    pub spotted_port_ships: BTreeMap<ShipId, SpottedPortShipView>,
    /// Spotted non-friendly naval task forces inside the derived AO.
    pub spotted_task_forces: BTreeMap<TaskForceId, SpottedTaskForceView>,
    /// Spotted non-friendly air wings inside the derived AO.
    pub spotted_air_wings: BTreeMap<AirWingId, SpottedAirWingView>,
    /// Spotted non-friendly Field HQs inside the derived AO.
    pub spotted_field_hqs: BTreeMap<CommandNodeId, SpottedFieldHqView>,
    /// Spotted non-friendly fixed attachments inside the derived AO.
    pub spotted_fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

impl TheaterFowSlice {
    /// Deserializes and validates a [`TheaterFowSlice`] from JSON without reflecting untrusted input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON, unknown fields,
    /// non-ascending/duplicate `hex_id` ordering, or inverted `ao_bounds`.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        let parsed: Self = serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize TheaterFowSlice JSON",
            )
        })?;
        if let Some(bounds) = parsed.ao_bounds
            && (bounds.min_x > bounds.max_x || bounds.min_y > bounds.max_y)
        {
            return Err(FowError::new(
                FowErrorCode::SerializationError,
                "TheaterFowSlice ao_bounds must not be inverted",
            ));
        }
        validate_strictly_ascending_hex_ids(&parsed.hexes)?;
        Ok(parsed)
    }
}

/// Combined immutable terrain/infrastructure and allowlisted dynamic state for one rendered hex tile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderHexTile {
    /// Row-major dense hex identifier.
    pub hex_id: HexId,
    /// 2D flat-top `odd-q` hex coordinate.
    pub coord: HexCoord,
    /// Static terrain classification.
    pub terrain: TerrainType,
    /// Static weather zone identifier.
    pub weather_zone_id: WeatherZoneId,
    /// Static sea zone identifier for sea hexes, or `None`.
    pub sea_zone_id: Option<SeaZoneId>,
    /// Optional static city display name.
    pub city_name: Option<String>,
    /// Static victory point value.
    pub victory_points: u16,
    /// Static naval port level.
    pub port_level: u8,
    /// Static airfield level.
    pub airfield_level: u8,
    /// Static supply depot level.
    pub depot_level: u8,
    /// Whether this hex has a railway line.
    pub rail: bool,
    /// Whether this hex has a road network.
    pub road: bool,
    /// 6-bit river edge bitmask.
    pub river_mask: u8,
    /// 6-bit strait edge bitmask.
    pub strait_mask: u8,
    /// Whether this hex contains a static resource deposit.
    pub has_deposit: bool,
    /// Viewing-side effective visibility (`Persistent` in observer mode).
    pub visibility: HexVisibility,
    /// Public controlling nation, if owned.
    pub owner: Option<NationId>,
    /// Own-active-only (or observer) supply level.
    pub supply_level: Option<u16>,
    /// Own-active or visible infrastructure damage.
    pub infra_damage: Option<u16>,
    /// Own-active or visible air interdiction level.
    pub air_interdiction: Option<u16>,
    /// Own-active or visible fortification level.
    pub fort_level: Option<u8>,
    /// Own-active or visible civilian factory count.
    pub civilian_factories: Option<u16>,
    /// Own-active or visible military factory count.
    pub military_factories: Option<u16>,
    /// Own-active or visible resource deposit mine development flag.
    pub mine_developed: Option<bool>,
}

/// One `16x16` spatial chunk inside a viewport-bounded [`RenderSlice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderSliceChunk {
    /// Row-major `16x16` chunk identifier.
    pub chunk_id: u32,
    /// 0-based chunk column index.
    pub chunk_x: u16,
    /// 0-based chunk row index.
    pub chunk_y: u16,
    /// Viewing-side monotonic revision stamp for this chunk.
    pub chunk_revision: u32,
    /// In-bounds rendered hex tiles inside this chunk in row-major order.
    pub hexes: Vec<RenderHexTile>,
    /// Detailed friendly (or all active in observer mode) non-embarked ground units sorted by ID.
    pub detailed_ground_units: Vec<DetailedGroundUnitView>,
    /// Detailed friendly (or all active in observer mode) port ships sorted by ID.
    pub detailed_port_ships: Vec<DetailedPortShipView>,
    /// Detailed friendly (or all active in observer mode) naval task forces sorted by ID.
    pub detailed_task_forces: Vec<DetailedTaskForceView>,
    /// Detailed friendly (or all active in observer mode) air wings sorted by ID.
    pub detailed_air_wings: Vec<DetailedAirWingView>,
    /// Detailed friendly (or all active in observer mode) Field HQs sorted by ID.
    pub detailed_field_hqs: Vec<FieldHqView>,
    /// Detailed friendly (or all active in observer mode) fixed attachments sorted by ID.
    pub detailed_fixed_attachments: Vec<FixedAttachmentView>,
    /// Spotted non-friendly land ground units sorted by ID (empty in observer mode).
    pub spotted_ground_units: Vec<SpottedGroundUnitView>,
    /// Spotted non-friendly port ships sorted by ID (empty in observer mode).
    pub spotted_port_ships: Vec<SpottedPortShipView>,
    /// Spotted non-friendly task forces sorted by ID (empty in observer mode).
    pub spotted_task_forces: Vec<SpottedTaskForceView>,
    /// Spotted non-friendly air wings sorted by ID (empty in observer mode).
    pub spotted_air_wings: Vec<SpottedAirWingView>,
    /// Spotted non-friendly Field HQs sorted by ID (empty in observer mode).
    pub spotted_field_hqs: Vec<SpottedFieldHqView>,
    /// Spotted non-friendly fixed attachments sorted by ID (empty in observer mode).
    pub spotted_fixed_attachments: Vec<FixedAttachmentView>,
}

/// Allowlisted sea convoy route overlay projected into [`RenderSlice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderConvoyRouteView {
    /// Sending major power identifier.
    pub sender: MajorPowerId,
    /// Receiving major power identifier.
    pub receiver: MajorPowerId,
    /// Origin port coordinate.
    pub origin_port: HexCoord,
    /// Destination port coordinate.
    pub dest_port: HexCoord,
    /// Ordered sea-zone path traversed by this convoy route.
    pub sea_zone_path: Vec<SeaZoneId>,
    /// Current interdiction level in basis points.
    pub current_interdiction_bps: u16,
}

/// Allowlisted on-map Field HQ-to-subordinate command link overlay projected into [`RenderSlice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderCommandLinkView {
    /// Owning on-map Field HQ command node identifier.
    pub hq_id: CommandNodeId,
    /// Field HQ land hex coordinate.
    pub hq_hex: HexCoord,
    /// Directly attached on-map non-embarked subordinate entity reference.
    pub subordinate: CommandableEntityRef,
    /// Subordinate entity hex coordinate.
    pub subordinate_hex: HexCoord,
}

/// Viewport-bounded, `Serialize`-only render projection constructed exclusively by `fog_of_war`
/// (`CINV-2`, `CINV-8`, `RSK-071`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(
    feature = "codegen",
    derive(schemars::JsonSchema, ts_rs::TS),
    schemars(deny_unknown_fields)
)]
pub struct RenderSlice {
    viewing_side: Option<SideId>,
    is_observer: bool,
    turn: u32,
    active_side: PlayableSide,
    active_power: MajorPowerId,
    victor: Option<PlayableSide>,
    state_revision: u32,
    viewport: HexRect,
    chunks: Vec<RenderSliceChunk>,
    weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
    convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView>,
    command_links: Vec<RenderCommandLinkView>,
}

impl RenderSlice {
    /// Crate-private constructor enforcing `fog_of_war`'s sole [`RenderSlice`] construction boundary.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        viewing_side: Option<SideId>,
        is_observer: bool,
        turn: u32,
        active_side: PlayableSide,
        active_power: MajorPowerId,
        victor: Option<PlayableSide>,
        state_revision: u32,
        viewport: HexRect,
        chunks: Vec<RenderSliceChunk>,
        weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
        convoy_routes: BTreeMap<ConvoyRouteId, RenderConvoyRouteView>,
        command_links: Vec<RenderCommandLinkView>,
    ) -> Self {
        Self {
            viewing_side,
            is_observer,
            turn,
            active_side,
            active_power,
            victor,
            state_revision,
            viewport,
            chunks,
            weather_zones,
            convoy_routes,
            command_links,
        }
    }

    /// Returns the viewing side identifier (`Some` in faction mode, `None` in observer mode).
    pub fn viewing_side(&self) -> Option<&SideId> {
        self.viewing_side.as_ref()
    }

    /// Returns `true` when this slice was projected in unmasked observer mode.
    pub const fn is_observer(&self) -> bool {
        self.is_observer
    }

    /// Returns the current 1-based campaign turn number.
    pub const fn turn(&self) -> u32 {
        self.turn
    }

    /// Returns the currently active playable side.
    pub const fn active_side(&self) -> PlayableSide {
        self.active_side
    }

    /// Returns the currently active major power identifier.
    pub fn active_power(&self) -> &MajorPowerId {
        &self.active_power
    }

    /// Returns the permanent campaign victor, if declared.
    pub const fn victor(&self) -> Option<PlayableSide> {
        self.victor
    }

    /// Returns the viewing-side (or observer) monotonic state revision stamp.
    pub const fn state_revision(&self) -> u32 {
        self.state_revision
    }

    /// Returns the requested viewport bounding rectangle.
    pub const fn viewport(&self) -> HexRect {
        self.viewport
    }

    /// Returns intersecting `16x16` chunks in row-major order.
    pub fn chunks(&self) -> &[RenderSliceChunk] {
        &self.chunks
    }

    /// Returns weather states for weather zones intersecting the viewport chunks.
    pub fn weather_zones(&self) -> &BTreeMap<WeatherZoneId, WeatherState> {
        &self.weather_zones
    }

    /// Returns allowlisted convoy route overlays intersecting the viewport chunks.
    pub fn convoy_routes(&self) -> &BTreeMap<ConvoyRouteId, RenderConvoyRouteView> {
        &self.convoy_routes
    }

    /// Returns allowlisted command links intersecting the viewport chunks sorted by `(hq_id, subordinate)`.
    pub fn command_links(&self) -> &[RenderCommandLinkView] {
        &self.command_links
    }
}

/// Full-map unmasked observer projection gated behind live `victor.is_some()` or read-only replay
/// (`RSK-082`, `RSK-122`, `RSK-134`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ObserverView {
    /// Current 1-based campaign turn number.
    pub turn: u32,
    /// Currently active playable side.
    pub active_side: PlayableSide,
    /// Currently active major power.
    pub active_power: MajorPowerId,
    /// Permanent campaign victor, if declared.
    pub victor: Option<PlayableSide>,
    /// Monotonic observer state revision stamp.
    pub state_revision: u32,
    /// Map width in hex columns.
    pub map_width: u16,
    /// Map height in hex rows.
    pub map_height: u16,
    /// Live weather state across all weather zones.
    pub weather_zones: BTreeMap<WeatherZoneId, WeatherState>,
    /// Unmasked diplomatic state across all nations and pending decisions.
    pub diplomacy: FowDiplomacyView,
    /// Observer-only set of fired one-shot declarative campaign events.
    pub fired_one_shot_events: BTreeSet<EventId>,
    /// Observer-only active campaign decision flags.
    pub decision_flags: BTreeMap<String, bool>,
    /// Unmasked economy state across all major powers and convoy routes.
    pub economy: FowEconomyView,
    /// Unmasked active combat support state, if any.
    pub combat_support: Option<CombatSupportView>,
    /// All map hexes sorted ascending by `hex_id` with `HexVisibility::Persistent`.
    pub hexes: Vec<FowHexView>,
    /// All command hierarchy nodes across all major powers.
    pub command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    /// All active ground units across all nations.
    pub ground_units: BTreeMap<UnitId, DetailedGroundUnitView>,
    /// All active port ships across all nations.
    pub port_ships: BTreeMap<ShipId, DetailedPortShipView>,
    /// All active naval task forces across all nations.
    pub task_forces: BTreeMap<TaskForceId, DetailedTaskForceView>,
    /// All active air wings across all nations.
    pub air_wings: BTreeMap<AirWingId, DetailedAirWingView>,
    /// All active fixed hex attachments across all major powers.
    pub fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentView>,
}

impl ObserverView {
    /// Deserializes and structurally validates an [`ObserverView`] from JSON without reflecting input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON, unknown fields, zero
    /// map dimensions, non-ascending/duplicate `hex_id`, out-of-bounds `hex_id`, or `coord` mismatch.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        let parsed: Self = serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize ObserverView JSON",
            )
        })?;
        validate_full_map_hexes(parsed.map_width, parsed.map_height, &parsed.hexes)?;
        Ok(parsed)
    }
}

/// Per-side Fog-of-War filtered mirror of all 10 `sim_core::DomainEvent` variants (`CINV-2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum FilteredDomainEvent {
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
        /// Playable side that forced capitulation.
        victor_side: PlayableSide,
    },
    /// A moving ground unit halted upon an unexpected enemy encounter.
    SurpriseEncounter {
        /// Moving ground unit identifier.
        moving_unit_id: UnitId,
        /// Halting hex coordinate (`None` when redacted for an observer who cannot see it).
        halting_hex: Option<HexCoord>,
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
    /// A naval task force halted upon encountering non-combat sea units.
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
        /// Immutable faction side identifier.
        side_id: SideId,
    },
    /// An unaligned minor nation aligned with a controlling major power.
    MinorAligned {
        /// Aligned minor nation identifier.
        minor_nation_id: MinorNationId,
        /// Controlling major power identifier.
        controlling_major_power: MajorPowerId,
        /// Default command node (`Some` strictly for the controlling power's side).
        command_node_id: Option<CommandNodeId>,
    },
    /// A mid-game spawnable minor nation entered the campaign.
    MinorSpawned {
        /// Spawned minor nation identifier.
        minor_nation_id: MinorNationId,
        /// Controlling major power identifier.
        controlling_major_power: MajorPowerId,
        /// Default command node (`Some` strictly for the controlling power's side).
        command_node_id: Option<CommandNodeId>,
    },
    /// Ships and air wings at a captured facility were relocated or destroyed.
    FacilityReconciled {
        /// Captured facility hex coordinate.
        hex: HexCoord,
        /// Relocated ships (redacted to empty for non-owning observers).
        relocated_ships: Vec<ShipId>,
        /// Destroyed ships.
        destroyed_ships: Vec<ShipId>,
        /// Relocated air wings (redacted to empty for non-owning observers).
        relocated_air_wings: Vec<AirWingId>,
        /// Destroyed air wings.
        destroyed_air_wings: Vec<AirWingId>,
    },
    /// Campaign victory conditions were satisfied.
    VictoryTriggered {
        /// Winning playable side.
        winner: PlayableSide,
    },
}

/// Sequenced entry inside a side's filtered [`TurnEventLog`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TurnEventEntry {
    /// Per-side 0-based monotonic sequence index within the filtered turn log.
    pub sequence: u32,
    /// Filtered domain event payload.
    pub event: FilteredDomainEvent,
}

/// Bounded per-side filtered turn event log (`RSK-035`, `RSK-076`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct TurnEventLog {
    /// Viewing faction side identifier.
    pub viewing_side: SideId,
    /// Campaign turn associated with this log snapshot.
    pub turn: u32,
    /// Count of events dropped after reaching [`crate::MAX_TURN_EVENT_LOG_ENTRIES`].
    pub truncated_count: u32,
    /// Retained filtered event entries in emission order.
    pub entries: Vec<TurnEventEntry>,
}

impl TurnEventLog {
    /// Deserializes a [`TurnEventLog`] from JSON without reflecting untrusted input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON or unknown fields.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize TurnEventLog JSON",
            )
        })
    }
}

/// Domain classification for a combat engagement report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum CombatDomain {
    /// Standard land combat engagement.
    Ground,
    /// Surprise ambush triggered during movement.
    SurpriseAmbush,
    /// Surface or subsurface naval engagement.
    Naval,
    /// Amphibious landing assault against a coastal hex.
    Amphibious,
    /// Tactical air-to-air or air-to-surface engagement.
    Air,
    /// Strategic bombing raid against industry or infrastructure.
    StrategicBombing,
}

/// Typed identifier referencing a combat participant across all domains.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CombatParticipantRef {
    /// Ground combat unit participant.
    GroundUnit {
        /// Ground unit identifier.
        id: UnitId,
    },
    /// Naval task force participant.
    TaskForce {
        /// Task force identifier.
        id: TaskForceId,
    },
    /// Individual ship participant.
    Ship {
        /// Ship identifier.
        id: ShipId,
    },
    /// Air wing participant.
    AirWing {
        /// Air wing identifier.
        id: AirWingId,
    },
    /// Fixed hex attachment participant.
    FixedAttachment {
        /// Fixed attachment identifier.
        id: AttachmentId,
    },
}

/// Trusted peer-crate combat participant attribution inside [`RawCombatReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCombatParticipant {
    /// Participating entity reference.
    pub participant: CombatParticipantRef,
    /// Owning nation of this participant.
    pub owner_nation: NationId,
    /// Hex coordinate from which this participant engaged.
    pub hex: HexCoord,
}

/// Trusted peer-crate unfiltered combat report submitted to `FowSession` for per-side redaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawCombatReport {
    /// 1-based campaign turn when combat occurred.
    pub turn: u32,
    /// Combat engagement domain.
    pub domain: CombatDomain,
    /// Contested target hex coordinate.
    pub hex: HexCoord,
    /// Attacking faction side identifier.
    pub attacker_side: SideId,
    /// Defending faction side identifier.
    pub defender_side: SideId,
    /// Unfiltered attacking nations set.
    pub attacker_nations: BTreeSet<NationId>,
    /// Unfiltered defending nations set.
    pub defender_nations: BTreeSet<NationId>,
    /// Unfiltered attacking participants with origin hexes.
    pub attacker_participants: Vec<RawCombatParticipant>,
    /// Unfiltered defending participants with origin hexes.
    pub defender_participants: Vec<RawCombatParticipant>,
    /// Total attacker strength/HP losses in basis points.
    pub attacker_losses_bps: u32,
    /// Total defender strength/HP losses in basis points.
    pub defender_losses_bps: u32,
    /// Unfiltered destroyed attacking participants with origin hexes.
    pub attacker_destroyed: Vec<RawCombatParticipant>,
    /// Unfiltered destroyed defending participants with origin hexes.
    pub defender_destroyed: Vec<RawCombatParticipant>,
    /// Whether the contested hex changed ownership.
    pub hex_captured: bool,
    /// Whether close air support was applied.
    pub cas_applied: bool,
    /// Whether coastal shore bombardment was applied.
    pub shore_bombardment_applied: bool,
    /// Attacker's own combat support breakdown (stripped for all non-attacker sides).
    pub own_combat_support_summary: Option<CombatSupportView>,
    /// Infrastructure damage delta inflicted during combat.
    pub infra_damage_delta: u16,
}

/// Per-side Fog-of-War redacted combat report wire DTO (`CINV-2`, `RSK-035`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CombatReport {
    /// Per-side 0-based monotonic report sequence index.
    pub report_seq: u32,
    /// 1-based campaign turn when combat occurred.
    pub turn: u32,
    /// Combat engagement domain.
    pub domain: CombatDomain,
    /// Contested target hex coordinate.
    pub hex: HexCoord,
    /// Attacking faction side identifier.
    pub attacker_side: SideId,
    /// Defending faction side identifier.
    pub defender_side: SideId,
    /// Filtered attacking nations visible to the viewing side.
    pub attacker_nations: BTreeSet<NationId>,
    /// Filtered defending nations visible to the viewing side.
    pub defender_nations: BTreeSet<NationId>,
    /// Filtered attacking participants visible to the viewing side.
    pub attacker_participants: Vec<CombatParticipantRef>,
    /// Filtered defending participants visible to the viewing side.
    pub defender_participants: Vec<CombatParticipantRef>,
    /// Total attacker strength/HP losses in basis points.
    pub attacker_losses_bps: u32,
    /// Total defender strength/HP losses in basis points.
    pub defender_losses_bps: u32,
    /// Filtered destroyed attacking participants visible to the viewing side.
    pub attacker_destroyed: Vec<CombatParticipantRef>,
    /// Filtered destroyed defending participants visible to the viewing side.
    pub defender_destroyed: Vec<CombatParticipantRef>,
    /// Whether the contested hex changed ownership.
    pub hex_captured: bool,
    /// Whether close air support was applied.
    pub cas_applied: bool,
    /// Whether coastal shore bombardment was applied.
    pub shore_bombardment_applied: bool,
    /// Attacker's combat support summary (`Some` strictly for `attacker_side`, else `None`).
    pub own_combat_support_summary: Option<CombatSupportView>,
    /// Infrastructure damage delta inflicted during combat.
    pub infra_damage_delta: u16,
}

impl CombatReport {
    /// Deserializes a [`CombatReport`] from JSON without reflecting untrusted input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON or unknown fields.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize CombatReport JSON",
            )
        })
    }
}

/// Bounded per-side filtered combat report log (`RSK-035`, `RSK-076`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CombatReportLog {
    /// Viewing faction side identifier.
    pub viewing_side: SideId,
    /// Campaign turn associated with this log snapshot.
    pub turn: u32,
    /// Count of reports dropped after reaching [`crate::MAX_COMBAT_REPORTS_PER_TURN`].
    pub truncated_count: u32,
    /// Retained filtered combat reports in emission order.
    pub reports: Vec<CombatReport>,
}

impl CombatReportLog {
    /// Deserializes a [`CombatReportLog`] from JSON without reflecting untrusted input.
    ///
    /// # Errors
    ///
    /// Returns [`crate::FowErrorCode::SerializationError`] on malformed JSON or unknown fields.
    pub fn from_json_str(raw: &str) -> Result<Self, FowError> {
        serde_json::from_str(raw).map_err(|_| {
            FowError::new(
                FowErrorCode::SerializationError,
                "failed to deserialize CombatReportLog JSON",
            )
        })
    }
}
