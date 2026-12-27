//! Canonical runtime domain structs, compact hex slots, effective tech-adjusted stat structs,
//! entity records, economy state, and `WorldDynamicState` checkpoint payload (`CINV-1`, `CINV-8`).

use std::collections::{BTreeMap, BTreeSet};

use scenario_schema::{
    AirWingId, AttachmentId, CommandNodeId, CommandNodeKind, ConvoyRouteId, HexDir, HexId,
    MajorPowerId, MaterialMap, NationId, NavalShipClass, PlayableSide, RoleBindingDef, RoleId,
    ScenarioBundleHash, SeaZoneId, ShipId, SideId, TaskForceId, TechTrackId, TerrainType, UnitId,
    UnitTypeId, WeatherZoneId,
};
use serde::{Deserialize, Serialize};

use crate::diplomacy::DiplomacyWeatherState;
use crate::dto::CommandableEntityRef;
use crate::error::{SimError, SimErrorCode};
use crate::math::VeterancyXp;

/// Interned index into `StaticScenario::nation_table`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct NationSlot(pub u16);

/// Interned index into `StaticScenario::weather_zone_table`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct WeatherZoneSlot(pub u16);

/// Interned index into `StaticScenario::sea_zone_table`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SeaZoneSlot(pub u16);

/// Row-major `16x16` spatial chunk identifier `(cy * chunk_cols + cx)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ChunkId(pub u32);

/// Inclusive 2D hex bounding rectangle for viewport chunk queries (`min_x..=max_x`, `min_y..=max_y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct HexRect {
    /// Inclusive minimum column index.
    pub min_x: u16,
    /// Inclusive minimum row index.
    pub min_y: u16,
    /// Inclusive maximum column index.
    pub max_x: u16,
    /// Inclusive maximum row index.
    pub max_y: u16,
}

/// Direct link from an on-map `FieldHq` to a directly attached on-map non-embarked subordinate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandLinkRef {
    /// Owning on-map `FieldHq` command node identifier.
    pub hq_id: CommandNodeId,
    /// Directly attached on-map subordinate entity reference.
    pub subordinate: CommandableEntityRef,
}

/// Result of querying static and dynamic `16x16` spatial chunks intersecting a [`HexRect`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ViewportChunkQuery {
    /// Intersecting chunk identifiers in row-major order.
    pub chunk_ids: Vec<ChunkId>,
    /// Ground units present in intersecting chunks.
    pub ground_units: BTreeSet<UnitId>,
    /// Task forces present in intersecting chunks.
    pub task_forces: BTreeSet<TaskForceId>,
    /// Air wings present in intersecting chunks.
    pub air_wings: BTreeSet<AirWingId>,
    /// Port ships present in intersecting chunks.
    pub port_ships: BTreeSet<ShipId>,
    /// On-map Field HQs present in intersecting chunks.
    pub field_hqs: BTreeSet<CommandNodeId>,
    /// Fixed hex attachments present in intersecting chunks.
    pub fixed_attachments: BTreeSet<AttachmentId>,
    /// Rasterized Field HQ command links intersecting these chunks.
    pub command_links: BTreeSet<CommandLinkRef>,
    /// Weather zones present in intersecting chunks.
    pub weather_zones: BTreeSet<WeatherZoneId>,
    /// Sea zones present in intersecting chunks.
    pub sea_zones: BTreeSet<SeaZoneId>,
    /// Convoy routes whose ports or sea zones intersect these chunks.
    pub convoy_routes: BTreeSet<ConvoyRouteId>,
}

/// Maps a [`HexDir`] to its pinned single-bit mask (`1 << i` in `HexDir::ALL` order).
pub(crate) const fn hex_dir_bit(direction: HexDir) -> u8 {
    match direction {
        HexDir::N => 1 << 0,
        HexDir::NE => 1 << 1,
        HexDir::SE => 1 << 2,
        HexDir::S => 1 << 3,
        HexDir::SW => 1 << 4,
        HexDir::NW => 1 << 5,
    }
}

/// Compact flat `Copy` immutable hex terrain and infrastructure entry (`CINV-8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticHex {
    /// Resolved terrain type.
    pub terrain: TerrainType,
    /// Interned weather zone slot.
    pub weather_zone: WeatherZoneSlot,
    /// Interned sea zone slot for sea hexes, or `None` for land hexes.
    pub sea_zone: Option<SeaZoneSlot>,
    /// Victory point value.
    pub victory_points: u16,
    /// Static naval port level.
    pub port_level: u8,
    /// Static airfield level.
    pub airfield_level: u8,
    /// Static supply depot level.
    pub depot_level: u8,
    /// Baseline fortification level from scenario setup.
    pub base_fort_level: u8,
    /// Whether this hex has a railway line.
    pub rail: bool,
    /// Whether this hex has a road network.
    pub road: bool,
    /// 6-bit river edge mask pinned to `1 << i` in `HexDir::ALL` order.
    pub river_mask: u8,
    /// 6-bit strait edge mask pinned to `1 << i` in `HexDir::ALL` order.
    pub strait_mask: u8,
}

impl StaticHex {
    /// Returns `true` if `dir` has a river edge on this hex.
    pub const fn has_river(self, dir: HexDir) -> bool {
        (self.river_mask & hex_dir_bit(dir)) != 0
    }

    /// Returns `true` if `dir` has a strait edge on this hex.
    pub const fn has_strait(self, dir: HexDir) -> bool {
        (self.strait_mask & hex_dir_bit(dir)) != 0
    }
}

/// Tech-adjusted effective statistics for a ground unit type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveGroundStats {
    /// Base maximum unit strength.
    pub max_strength: u16,
    /// Tech-adjusted soft attack factor.
    pub soft_attack: u16,
    /// Tech-adjusted hard attack factor.
    pub hard_attack: u16,
    /// Armor hardness fraction in basis points.
    pub hardness_bps: u16,
    /// Tech-adjusted defensive factor.
    pub defense: u16,
    /// Tech-adjusted movement allowance (`1..=u8::MAX`).
    pub movement_points: u8,
    /// Tech-adjusted sensor radius (`0..=u8::MAX`).
    pub sensor_range: u8,
    /// Supply consumption per turn.
    pub supply_use: u16,
    /// Fuel consumption per turn.
    pub fuel_use: u16,
}

/// Tech-adjusted effective statistics for a naval ship type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveNavalStats {
    /// Base maximum hull hit points.
    pub max_hp: u16,
    /// Tech-adjusted surface gunfire rating.
    pub surface_attack: u16,
    /// Tech-adjusted anti-aircraft defense rating.
    pub anti_air: u16,
    /// Tech-adjusted anti-submarine warfare (ASW) rating.
    pub asw: u16,
    /// Tech-adjusted hull armor protection rating.
    pub armor: u16,
    /// Tech-adjusted cruising speed in knots (`1..=u8::MAX`).
    pub speed_knots: u8,
    /// Tech-adjusted operational range in hexes (`1..=u16::MAX`).
    pub range_hexes: u16,
    /// Tech-adjusted sensor radius (`0..=u8::MAX`).
    pub sensor_range: u8,
    /// Fuel consumption per turn.
    pub fuel_use: u16,
    /// Naval hull classification.
    pub ship_class: NavalShipClass,
    /// Amphibious lift capacity in ground units.
    pub amphibious_capacity: u8,
}

/// Tech-adjusted effective statistics for an air wing type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectiveAirStats {
    /// Base maximum airframe strength.
    pub max_strength: u16,
    /// Tech-adjusted air-to-air combat rating.
    pub air_attack: u16,
    /// Tech-adjusted tactical ground attack rating.
    pub ground_attack: u16,
    /// Tech-adjusted naval strike attack rating.
    pub naval_attack: u16,
    /// Tech-adjusted strategic bombing rating.
    pub strategic_bombing: u16,
    /// Tech-adjusted defensive survivability rating.
    pub defense: u16,
    /// Tech-adjusted operational range in hexes (`1..=u16::MAX`).
    pub range_hexes: u16,
    /// Tech-adjusted sensor radius (`0..=u8::MAX`).
    pub sensor_range: u8,
    /// Fuel consumption per turn.
    pub fuel_use: u16,
}

/// Active close air support and coastal shore-bombardment modifiers attached to the current turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombatSupportInput {
    /// Target land hex receiving combat support.
    pub target_hex: HexId,
    /// Attacking playable side receiving support.
    pub attacker_side: PlayableSide,
    /// Additive CAS attack modifier in basis points.
    pub cas_attack_bonus_bps: i32,
    /// Defender penalty from CAS in basis points.
    pub cas_defense_penalty_bps: i32,
    /// Additive shore-bombardment attack modifier in basis points.
    pub shore_bombardment_attack_bonus_bps: i32,
    /// Defender penalty from shore bombardment in basis points.
    pub shore_bombardment_defense_penalty_bps: i32,
    /// Supporting active air wings belonging to `attacker_side`.
    pub supporting_air_wings: BTreeSet<AirWingId>,
    /// Supporting active naval task forces belonging to `attacker_side`.
    pub supporting_task_forces: BTreeSet<TaskForceId>,
}

/// Authoritative turn progression, PRNG seed, sequence counters, and victory header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TurnMetaState {
    /// Match-wide deterministic PRNG seed.
    pub match_seed: u64,
    /// 1-based current campaign turn.
    pub turn: u32,
    /// Currently active playable side.
    pub active_side: PlayableSide,
    /// Currently active major power on `active_side`.
    pub active_power: MajorPowerId,
    /// Authoritative action sequence counter (ground-truth, excluded from `FowView`).
    pub action_seq: u64,
    /// Next monotonic sequence integer for `dyn_*_<seq>` runtime entity ID allocation.
    pub next_entity_seq: u64,
    /// Campaign winner once victory has been triggered (strictly one-way).
    pub victor: Option<PlayableSide>,
    /// Optional active combat support input cleared on turn advance.
    pub combat_support: Option<CombatSupportInput>,
}

/// Compact flat `Copy` dynamic per-hex runtime state stored in `WorldState::hexes`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HexDynamicState {
    /// Current controlling nation slot (`None` for sea or unowned land).
    pub owner: Option<NationSlot>,
    /// Current supply level on this hex.
    pub supply_level: u16,
    /// Accumulated infrastructure damage on this hex.
    pub infra_damage: u16,
    /// Accumulated air interdiction level on this hex.
    pub air_interdiction: u16,
    /// Current fortification level.
    pub fort_level: u8,
    /// Active civilian factories on this owned land hex.
    pub civilian_factories: u16,
    /// Active military factories on this owned land hex.
    pub military_factories: u16,
    /// Whether a resource deposit mine on this hex is developed.
    pub mine_developed: bool,
}

/// Spatial custody location of an active ground unit (land hex XOR embarked transport).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GroundUnitLocation {
    /// Deployed on an in-bounds land hex.
    LandHex {
        /// Occupied land hex identifier.
        hex: HexId,
    },
    /// Embarked aboard an active naval task force.
    Embarked {
        /// Carrying naval task force identifier.
        task_force_id: TaskForceId,
    },
}

/// Canonical runtime state of an active ground combat unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundUnitState {
    /// Ground unit template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or aligned minor nation.
    pub owner_nation: NationId,
    /// Direct parent `TheaterBranchCommand` or `FieldHq` node.
    pub command_node_id: CommandNodeId,
    /// Spatial location (`LandHex` or `Embarked`).
    pub location: GroundUnitLocation,
    /// Active combat strength in basis points (`1..=BPS_SCALE`).
    pub strength_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy: VeterancyXp,
    /// Current entrenchment level.
    pub entrenchment: u8,
    /// Remaining movement points for the current turn.
    pub movement_points_remaining: u8,
    /// Whether the unit has acted this turn.
    pub has_acted: bool,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Canonical runtime state of an active ship stationed in a land port.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortShipState {
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or aligned minor nation.
    pub owner_nation: NationId,
    /// Direct parent `TheaterBranchCommand` or `FieldHq` node.
    pub command_node_id: CommandNodeId,
    /// Port hex where this ship is stationed.
    pub port_hex: HexId,
    /// Active hull hit points in basis points (`1..=BPS_SCALE`).
    pub hp_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy: VeterancyXp,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Canonical runtime state of an individual ship operating inside a [`TaskForceState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipRecord {
    /// Naval ship template identifier.
    pub unit_type_id: UnitTypeId,
    /// Preserved original owning nation of this ship.
    pub owner_nation: NationId,
    /// Active hull hit points in basis points (`1..=BPS_SCALE`).
    pub hp_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy: VeterancyXp,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
}

/// Active persisted convoy mission kind (excludes `Clear` so idle is uniquely `None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ActiveConvoyMissionKind {
    /// Raiding an enemy convoy route.
    Raid,
    /// Escorting a friendly convoy route.
    Escort,
}

/// Active convoy route mission assignment stored on a [`TaskForceState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct ConvoyMissionAssignment {
    /// Target convoy route identifier.
    pub route_id: ConvoyRouteId,
    /// Active mission kind (`raid` or `escort`).
    pub mission: ActiveConvoyMissionKind,
}

/// Canonical runtime state of a sea-deployed naval task force.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskForceState {
    /// Owning nation of the task force.
    pub owner_nation: NationId,
    /// Direct parent `TheaterBranchCommand` or `FieldHq` node.
    pub command_node_id: CommandNodeId,
    /// Current sea hex position.
    pub sea_hex: HexId,
    /// Non-empty map of ships currently conserved inside this task force.
    pub ships: BTreeMap<ShipId, ShipRecord>,
    /// Ground units currently embarked aboard this task force.
    pub embarked_ground_units: BTreeSet<UnitId>,
    /// Optional active convoy escort or raid mission.
    pub convoy_mission: Option<ConvoyMissionAssignment>,
    /// Remaining naval movement points for the current turn.
    pub movement_points_remaining: u8,
    /// Whether this task force has acted this turn.
    pub has_acted: bool,
}

/// Active persisted air directive kind (excludes `StandDown` so idle is uniquely `None`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ActiveAirDirectiveKind {
    /// Air superiority sweeps.
    AirSuperiority,
    /// Close air support missions.
    CloseAirSupport,
    /// Interdiction missions.
    Interdiction,
    /// Strategic bombing missions.
    StrategicBombing,
    /// Aerial reconnaissance and naval patrol.
    ReconNavalPatrol,
}

/// Active operational air directive stored on an [`AirWingState`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveAirDirective {
    /// Active directive classification.
    pub directive: ActiveAirDirectiveKind,
    /// Target center hex identifier.
    pub target_hex: HexId,
    /// Operational mission radius in hexes.
    pub radius_hexes: u8,
}

/// Canonical runtime state of an active air wing stationed at an airfield.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirWingState {
    /// Air wing template identifier.
    pub unit_type_id: UnitTypeId,
    /// Owning major power or aligned minor nation.
    pub owner_nation: NationId,
    /// Direct parent `TheaterBranchCommand` or `FieldHq` node.
    pub command_node_id: CommandNodeId,
    /// Land airfield hex where this air wing is based.
    pub airfield_hex: HexId,
    /// Active airframe strength in basis points (`1..=BPS_SCALE`).
    pub strength_bps: u16,
    /// Cumulative combat veterancy experience.
    pub veterancy: VeterancyXp,
    /// Current hardware technology refit tier.
    pub refit_tier: u8,
    /// Optional active operational air directive.
    pub directive: Option<ActiveAirDirective>,
    /// Whether this air wing has acted this turn.
    pub has_acted: bool,
}

/// Canonical runtime state of a fixed hex fortification, AA, or coastal-battery attachment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixedAttachmentState {
    /// Unique attachment identifier (matches map key in `EntityState::fixed_attachments`).
    pub id: AttachmentId,
    /// Owning major power.
    pub owner_power: MajorPowerId,
    /// Owned land hex containing this attachment.
    pub hex: HexId,
    /// Additional fortification bonus.
    pub fort_bonus: u8,
    /// Anti-aircraft rating.
    pub aa_rating: u16,
    /// Coastal battery rating (`> 0` requires adjacency to at least one sea hex).
    pub coastal_battery: u16,
}

/// Canonical runtime command hierarchy node owned strictly by a `MajorPower`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "codegen", derive(schemars::JsonSchema, ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct CommandNodeState {
    /// Owning major power identifier.
    pub major_power_id: MajorPowerId,
    /// Parent command node within the same major power (`None` only for `NationalHighCommand`).
    pub parent: Option<CommandNodeId>,
    /// Command node tier and optional on-map position for `FieldHq`.
    pub kind: CommandNodeKind,
}

/// Canonical persisted entity tables and command-staff role bindings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntityState {
    /// Acyclic 3-tier command hierarchy across all major powers.
    pub command_nodes: BTreeMap<CommandNodeId, CommandNodeState>,
    /// Canonical persisted role bindings per major power.
    pub power_roles: BTreeMap<MajorPowerId, BTreeMap<RoleId, RoleBindingDef>>,
    /// Active ground units keyed by [`UnitId`].
    pub ground_units: BTreeMap<UnitId, GroundUnitState>,
    /// Active ships stationed in ports keyed by [`ShipId`].
    pub port_ships: BTreeMap<ShipId, PortShipState>,
    /// Active sea-deployed naval task forces keyed by [`TaskForceId`].
    pub task_forces: BTreeMap<TaskForceId, TaskForceState>,
    /// Active air wings stationed at airfields keyed by [`AirWingId`].
    pub air_wings: BTreeMap<AirWingId, AirWingState>,
    /// Active fixed hex attachments keyed by [`AttachmentId`].
    pub fixed_attachments: BTreeMap<AttachmentId, FixedAttachmentState>,
}

/// Per-major-power resource stockpile and industrial capacity state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerEconomyState {
    /// Canonical zero-stripped raw material stockpiles.
    pub materials: MaterialMap,
    /// Non-negative fuel stockpile.
    pub fuel: i64,
    /// Non-negative manpower reserve.
    pub manpower: i64,
    /// Non-negative available industrial capacity for the current turn.
    pub available_ic: i64,
    /// Last turn's industrial capacity headroom in basis points (`0..=BPS_SCALE`).
    pub last_ic_headroom_bps: u16,
}

/// Single queued production order for a major power.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionQueueItem {
    /// Unit template being produced.
    pub unit_type_id: UnitTypeId,
    /// Domain-matching deployment hex identifier.
    pub target_hex: HexId,
    /// Assigned `TheaterBranchCommand` or `FieldHq` node.
    pub command_node_id: CommandNodeId,
    /// Nation that will own the deployed unit.
    pub owner_nation: NationId,
    /// Remaining industrial capacity needed (`0..=total_ic`).
    pub remaining_ic: i64,
    /// Total industrial capacity cost of the item (`>= remaining_ic`).
    pub total_ic: i64,
}

/// Canonical normalized economy, technology, production, and convoy interdiction state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EconomyState {
    /// Per-major-power stockpiles keyed 1:1 with declared major powers.
    pub stockpiles: BTreeMap<MajorPowerId, PowerEconomyState>,
    /// Monotonically unlocked hardware technology tiers (zero entries and empty maps stripped).
    pub unlocked_tech_tier: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, u8>>,
    /// Accumulated research IC progress per track (zero entries and empty maps stripped).
    pub tech_progress_ic: BTreeMap<MajorPowerId, BTreeMap<TechTrackId, i64>>,
    /// Per-major-power production queues keyed 1:1 with declared major powers.
    pub production_queue: BTreeMap<MajorPowerId, Vec<ProductionQueueItem>>,
    /// Per-route convoy interdiction level in basis points keyed 1:1 with declared convoy routes.
    pub convoy_interdiction_bps: BTreeMap<ConvoyRouteId, u16>,
}

/// Serializable dynamic checkpoint payload excluding derived `spatial_index` and `role_topology`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldDynamicState {
    /// Canonical hash of the originating [`scenario_schema::ScenarioBundle`].
    pub bundle_hash: ScenarioBundleHash,
    /// Canonical sorted nation interning table matching [`crate::StaticScenario::nation_table`].
    pub nation_table: Vec<NationId>,
    /// Turn metadata, seed, sequences, and combat support state.
    pub turn_meta: TurnMetaState,
    /// Dense flat per-hex dynamic state arena (`width * height`).
    pub hexes: Vec<HexDynamicState>,
    /// Canonical entity tables and persisted role bindings.
    pub entities: EntityState,
    /// Normalized stockpiles, tech tiers, progress, production queues, and convoy interdiction.
    pub economy: EconomyState,
    /// Diplomacy, weather, decision flags, fired one-shot events, and pending decisions.
    pub diplomacy_weather: DiplomacyWeatherState,
    /// Turn-cleared transient recon/contact reveal sets per side.
    pub transient_reveals: BTreeMap<SideId, BTreeSet<HexId>>,
}

impl WorldDynamicState {
    /// Deserializes a `WorldDynamicState` from JSON without reflecting untrusted input in errors.
    ///
    /// # Errors
    ///
    /// Returns [`SimErrorCode::SerializationError`] on malformed JSON or unknown fields.
    pub fn from_json_str(raw: &str) -> Result<Self, SimError> {
        serde_json::from_str(raw).map_err(|_| {
            SimError::new(
                SimErrorCode::SerializationError,
                "failed to deserialize WorldDynamicState JSON",
            )
        })
    }
}
