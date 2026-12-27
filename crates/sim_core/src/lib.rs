#![cfg_attr(
    not(test),
    deny(
        clippy::panic,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

//! Deterministic simulation kernel, canonical runtime state model, spatial indexing, stateless
//! SHA-256 counter PRNG, and cross-language wire DTOs for `open-hex`.

mod checkpoint;
mod diplomacy;
mod dto;
mod error;
mod hash;
mod math;
mod mutators;
mod rng;
mod spatial;
mod state;
mod static_scenario;
mod types;

pub use diplomacy::{
    DiplomacyWeatherState, DiplomaticStatusView, MajorPowerState, MinorNationState,
    NationDiplomaticStatus, can_attack_or_raid, can_share_friendly_access,
};
pub use dto::{
    AirDirectiveKind, CampaignAction, CommandNodeSummary, CommandableEntityRef, ConvoyMissionKind,
    DomainEvent, EconomyAction, GroundAction, MemoryBankKind, MemoryEnvelope, NavalAirAction,
    PowerRoleTopology, RefitEntityRef, RoleCommandNodeKind, RoleTopology, TurnAction,
};
pub use error::{SimError, SimErrorCode};
pub use hash::compute_world_state_hash;
pub use math::{
    DigestHex, SafeI64, VeterancyTier, VeterancyXp, WorldStateHash, apply_modifier_bps_u16,
    checked_add_materials, checked_sub_materials, material_amount, normalize_material_map,
    scale_bps_i64, scale_bps_u32,
};
pub use rng::{AiRngKey, EntityRngKey, SimDomainId, SimPhaseId, SimRngKey};
pub use spatial::DynamicChunkRef;
pub use state::WorldState;
pub use static_scenario::{StaticChunkRef, StaticScenario, hex_distance};
pub use types::{
    ActiveAirDirective, ActiveAirDirectiveKind, ActiveConvoyMissionKind, AirWingState, ChunkId,
    CombatSupportInput, CommandLinkRef, CommandNodeState, ConvoyMissionAssignment, EconomyState,
    EffectiveAirStats, EffectiveGroundStats, EffectiveNavalStats, EntityState,
    FixedAttachmentState, GroundUnitLocation, GroundUnitState, HexDynamicState, HexRect,
    NationSlot, PortShipState, PowerEconomyState, ProductionQueueItem, SeaZoneSlot, ShipRecord,
    StaticHex, TaskForceState, TurnMetaState, ViewportChunkQuery, WeatherZoneSlot,
    WorldDynamicState,
};

// Normative re-exports from `scenario_schema` (§2.2).
pub use scenario_schema::{
    AirWingId, AirWingTypeDef, AttachmentId, CANONICAL_HASH_VERSION, CalendarSpec, CommandNodeId,
    CommandNodeKind, ConditionExpr, ConvoyRouteDef, ConvoyRouteId, DEFAULT_MATERIAL_ID,
    DecisionOptionDef, DecisionOptionId, DecisionSpec, DeclarativeEventDef, DepositDef,
    EventEffect, EventId, EventsSpec, FactoryRules, GroundUnitTypeDef, HexCoord, HexDir, HexId,
    InitialAlignment, MAX_HEX_COUNT, MAX_MAJOR_POWERS, MAX_STAFF_STAGES, MAX_TECH_AFFINITY_BPS,
    MAX_THEATERS_PER_POWER, MajorPowerDef, MajorPowerId, MaterialId, MaterialMap, MinorNationDef,
    MinorNationId, MobilizationUnitDef, NationId, NavalShipClass, NavalShipTypeDef, PlayableSide,
    RULESET_VERSION, RoleArchetype, RoleBindingDef, RoleId, SCHEMA_VERSION, ScenarioBundle,
    ScenarioBundleHash, ScenarioMeta, SeaZoneDef, SeaZoneId, Season, ShipId, SideDef, SideId,
    StaffStageDef, StaffStagePhase, StageId, TaskForceId, TechSpec, TechTierModifiers,
    TechTrackDef, TechTrackId, TerrainType, UnitId, UnitTypeId, UnitTypesSpec, WeatherSpec,
    WeatherState, WeatherZoneDef, WeatherZoneId, odd_q_neighbors,
};

/// Exact supported `MemoryEnvelope` schema version (`RSK-077`).
pub const MEMORY_SCHEMA_VERSION: &str = "1.0";
/// Spatial chunk edge length in hexes (`CINV-8`, `RSK-019`).
pub const CHUNK_SIZE: u16 = 16;
/// Basis-point 100% fixed-point denominator (`10_000` bps = 100%).
pub const BPS_SCALE: u16 = 10_000;
/// Maximum cumulative combat veterancy experience (`RSK-024`).
pub const MAX_VETERANCY_XP: u32 = 10_000;
/// Maximum safe integer representable losslessly as a JavaScript IEEE-754 `number` (`2^53 - 1`).
pub const MAX_JS_SAFE_INT: i64 = (1_i64 << 53) - 1;
/// Maximum UTF-8 byte length of a `MemoryEnvelope` payload (4 MiB).
pub const MAX_MEMORY_PAYLOAD_BYTES: u32 = 4 * 1024 * 1024;
